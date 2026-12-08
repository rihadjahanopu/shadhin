use std::borrow::Cow;
use std::collections::HashMap;

use ndarray::{Array2, ArrayD, ArrayView2, ArrayViewMut2, Axis, IxDyn, linalg::general_mat_mul};

use crate::error::VoiceError;
use crate::pure_nn::ops_shape::req;
use crate::pure_nn::proto::{OnnxAttribute, OnnxDtype};
use crate::pure_nn::tensor::{
    NnTensor, broadcast_shape, checked_element_count, make_standard_strides, normalize_axis,
};

pub fn exec_math_or_nn(
    op: &str,
    inputs: &[Option<&NnTensor>],
    attrs: &HashMap<String, OnnxAttribute>,
) -> Result<Option<Vec<NnTensor>>, VoiceError> {
    let out = match op {
        "Add" => vec![binary_arith(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            Arith::Add,
        )?],
        "Sub" => vec![binary_arith(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            Arith::Sub,
        )?],
        "Mul" => vec![binary_arith(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            Arith::Mul,
        )?],
        "Div" => vec![binary_arith(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            Arith::Div,
        )?],
        "Max" => vec![binary_arith(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            Arith::Max,
        )?],
        "Pow" => vec![op_pow(req(inputs, 0, op)?, req(inputs, 1, op)?)?],

        "Equal" => vec![binary_cmp(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            Cmp::Eq,
        )?],
        "LessOrEqual" => vec![binary_cmp(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            Cmp::Le,
        )?],
        "GreaterOrEqual" => vec![binary_cmp(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            Cmp::Ge,
        )?],
        "Not" => {
            let b = req(inputs, 0, op)?.to_bool_owned();
            vec![NnTensor::Bool(b.mapv(|v| !v))]
        }
        "Where" => vec![op_where(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            req(inputs, 2, op)?,
        )?],

        "Abs" => vec![unary_f32(req(inputs, 0, op)?, f32::abs)?],
        "Neg" => vec![match req(inputs, 0, op)? {
            NnTensor::F32(a) => NnTensor::F32(a.mapv(|v| -v)),
            NnTensor::I64(a) => NnTensor::I64(a.mapv(|v| -v)),
            NnTensor::I32(a) => NnTensor::I32(a.mapv(|v| -v)),
            _ => return Err(VoiceError::Inference("Unsupported Neg dtype".to_owned())),
        }],
        "Exp" => vec![unary_f32(req(inputs, 0, op)?, f32::exp)?],
        "Log" => vec![unary_f32(req(inputs, 0, op)?, f32::ln)?],
        "Sqrt" => vec![unary_f32(req(inputs, 0, op)?, f32::sqrt)?],
        "Sigmoid" => vec![unary_f32(req(inputs, 0, op)?, |v| {
            1.0 / (1.0 + (-v).exp())
        })?],
        "Tanh" => vec![unary_f32(req(inputs, 0, op)?, f32::tanh)?],
        "Relu" => vec![unary_f32(req(inputs, 0, op)?, |v| v.max(0.0))?],
        "Erf" => vec![unary_f32(req(inputs, 0, op)?, erf_f32)?],
        "Gelu" => vec![op_gelu(req(inputs, 0, op)?, attrs)?],
        "DequantizeLinear" => vec![op_dequantize_linear(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            inputs.get(2).and_then(|o| *o),
            attrs,
        )?],
        "DynamicQuantizeLinear" => op_dynamic_quantize_linear(req(inputs, 0, op)?)?,
        "MatMulInteger" => vec![op_matmul_integer(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            inputs.get(2).and_then(|o| *o),
            inputs.get(3).and_then(|o| *o),
        )?],
        "ConvInteger" => vec![op_conv_integer(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            inputs.get(2).and_then(|o| *o),
            inputs.get(3).and_then(|o| *o),
            attrs,
        )?],
        "LayerNormalization" => vec![op_layer_norm(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            inputs.get(2).and_then(|o| *o),
            attrs,
        )?],
        "Clip" => {
            let x = req(inputs, 0, op)?;
            let lo_t = inputs.get(1).and_then(|o| *o);
            let hi_t = inputs.get(2).and_then(|o| *o);
            vec![match x {
                NnTensor::F32(_) => {
                    let lo = lo_t
                        .and_then(|t| t.to_f32_owned().ok())
                        .and_then(|a| a.iter().copied().next())
                        .unwrap_or(f32::NEG_INFINITY);
                    let hi = hi_t
                        .and_then(|t| t.to_f32_owned().ok())
                        .and_then(|a| a.iter().copied().next())
                        .unwrap_or(f32::INFINITY);
                    unary_f32(x, |v| v.clamp(lo, hi))?
                }
                NnTensor::I64(a) => {
                    let lo = lo_t
                        .and_then(|t| t.to_i64_vec().first().copied())
                        .unwrap_or(i64::MIN);
                    let hi = hi_t
                        .and_then(|t| t.to_i64_vec().first().copied())
                        .unwrap_or(i64::MAX);
                    NnTensor::I64(a.mapv(|v| v.clamp(lo, hi)))
                }
                NnTensor::I32(a) => {
                    let lo = lo_t
                        .and_then(|t| t.to_i64_vec().first().copied())
                        .unwrap_or(i64::from(i32::MIN)) as i32;
                    let hi = hi_t
                        .and_then(|t| t.to_i64_vec().first().copied())
                        .unwrap_or(i64::from(i32::MAX)) as i32;
                    NnTensor::I32(a.mapv(|v| v.clamp(lo, hi)))
                }
                NnTensor::Bool(_) => {
                    return Err(VoiceError::Inference(
                        "Clip unsupported on Bool tensor".to_owned(),
                    ));
                }
                NnTensor::I8(a) => {
                    let lo = lo_t
                        .and_then(|t| t.to_i64_vec().first().copied())
                        .unwrap_or(i64::from(i8::MIN)) as i8;
                    let hi = hi_t
                        .and_then(|t| t.to_i64_vec().first().copied())
                        .unwrap_or(i64::from(i8::MAX)) as i8;
                    NnTensor::I8(a.mapv(|v| v.clamp(lo, hi)))
                }
                NnTensor::U8(a) => {
                    let lo = lo_t
                        .and_then(|t| t.to_i64_vec().first().copied())
                        .unwrap_or(i64::from(u8::MIN)) as u8;
                    let hi = hi_t
                        .and_then(|t| t.to_i64_vec().first().copied())
                        .unwrap_or(i64::from(u8::MAX)) as u8;
                    NnTensor::U8(a.mapv(|v| v.clamp(lo, hi)))
                }
            }]
        }
        "Cast" => {
            let x = req(inputs, 0, op)?;
            let to_i = attrs.get("to").and_then(|a| a.i).unwrap_or(1);
            let dt = OnnxDtype::from_proto_i32(to_i)?;
            vec![x.cast_to(dt)?]
        }

        "Softmax" => {
            let x = req(inputs, 0, op)?;
            let ax_i = attrs.get("axis").and_then(|a| a.i).unwrap_or(-1);
            vec![op_softmax(x, ax_i)?]
        }
        "ReduceMean" => {
            let x = req(inputs, 0, op)?;
            let axes = attrs.get("axes").map(|a| a.ints.as_slice());
            let keepdims = attrs.get("keepdims").and_then(|a| a.i).unwrap_or(1) != 0;
            vec![op_reduce(x, axes, keepdims, true)?]
        }
        "ReduceSum" => {
            let x = req(inputs, 0, op)?;
            let axes = inputs
                .get(1)
                .and_then(|o| *o)
                .map(NnTensor::to_i64_vec)
                .or_else(|| attrs.get("axes").map(|a| a.ints.clone()));
            let keepdims = attrs.get("keepdims").and_then(|a| a.i).unwrap_or(1) != 0;
            vec![op_reduce(x, axes.as_deref(), keepdims, false)?]
        }

        "MatMul" => vec![op_matmul(req(inputs, 0, op)?, req(inputs, 1, op)?)?],
        "Gemm" => {
            let a = req(inputs, 0, op)?;
            let b = req(inputs, 1, op)?;
            let c = inputs.get(2).and_then(|o| *o);
            let alpha = attrs.get("alpha").and_then(|a| a.f).unwrap_or(1.0);
            let beta = attrs.get("beta").and_then(|a| a.f).unwrap_or(1.0);
            let trans_a = attrs.get("transA").and_then(|a| a.i).unwrap_or(0) != 0;
            let trans_b = attrs.get("transB").and_then(|a| a.i).unwrap_or(0) != 0;
            vec![op_gemm(a, b, c, alpha, beta, trans_a, trans_b)?]
        }
        "Conv" => {
            let x = req(inputs, 0, op)?;
            let w = req(inputs, 1, op)?;
            let b = inputs.get(2).and_then(|o| *o);
            vec![op_conv(x, w, b, attrs)?]
        }
        "LSTM" => op_lstm(inputs, attrs)?,

        _ => return Ok(None),
    };
    Ok(Some(out))
}

#[derive(Clone, Copy)]
enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Max,
}

#[derive(Clone, Copy)]
enum Cmp {
    Eq,
    Le,
    Ge,
}

fn f32_cow(t: &ArrayD<f32>) -> Cow<'_, [f32]> {
    match t.as_slice() {
        Some(s) => Cow::Borrowed(s),
        None => Cow::Owned(t.iter().copied().collect()),
    }
}

fn unary_f32(x: &NnTensor, f: impl FnMut(f32) -> f32) -> Result<NnTensor, VoiceError> {
    let a = x.as_f32()?;
    Ok(NnTensor::F32(a.mapv(f)))
}

fn broadcast_loop<A: Copy, B: Copy, R: Copy + Default>(
    a: &[A],
    a_sh: &[usize],
    b: &[B],
    b_sh: &[usize],
    out_sh: &[usize],
    f: impl Fn(A, B) -> R,
) -> Vec<R> {
    let out_len: usize = out_sh.iter().product();
    if a_sh == out_sh && b_sh == out_sh {
        return a.iter().zip(b.iter()).map(|(&x, &y)| f(x, y)).collect();
    }
    if b.len() == 1 {
        let bv = b[0];
        return a.iter().map(|&x| f(x, bv)).collect();
    }
    if a.len() == 1 {
        let av = a[0];
        return b.iter().map(|&y| f(av, y)).collect();
    }
    // Fast path for trailing-dimension bias/scale broadcast (e.g. [N, T, D] + [D] or [1, 1, D]).
    if a_sh == out_sh
        && !out_sh.is_empty()
        && b.len() == *out_sh.last().unwrap_or(&0)
        && !b.is_empty()
    {
        let d = b.len();
        let mut dst = Vec::with_capacity(out_len);
        for chunk in a.chunks_exact(d) {
            for (&x, &y) in chunk.iter().zip(b.iter()) {
                dst.push(f(x, y));
            }
        }
        return dst;
    }
    if b_sh == out_sh
        && !out_sh.is_empty()
        && a.len() == *out_sh.last().unwrap_or(&0)
        && !a.is_empty()
    {
        let d = a.len();
        let mut dst = Vec::with_capacity(out_len);
        for chunk in b.chunks_exact(d) {
            for (&x, &y) in a.iter().zip(chunk.iter()) {
                dst.push(f(x, y));
            }
        }
        return dst;
    }

    let rank = out_sh.len();
    let out_st = make_standard_strides(out_sh);
    let a_st_raw = make_standard_strides(a_sh);
    let b_st_raw = make_standard_strides(b_sh);
    let mut a_st = vec![0usize; rank];
    let mut b_st = vec![0usize; rank];
    let adiff = rank - a_sh.len();
    for i in 0..a_sh.len() {
        a_st[adiff + i] = if a_sh[i] == 1 { 0 } else { a_st_raw[i] };
    }
    let bdiff = rank - b_sh.len();
    for i in 0..b_sh.len() {
        b_st[bdiff + i] = if b_sh[i] == 1 { 0 } else { b_st_raw[i] };
    }

    let mut dst = vec![R::default(); out_len];
    for (lin, slot) in dst.iter_mut().enumerate() {
        let mut rem = lin;
        let mut ai = 0usize;
        let mut bi = 0usize;
        for d in 0..rank {
            let c = rem / out_st[d];
            rem %= out_st[d];
            ai += c * a_st[d];
            bi += c * b_st[d];
        }
        *slot = f(a[ai], b[bi]);
    }
    dst
}

fn binary_arith(a: &NnTensor, b: &NnTensor, op: Arith) -> Result<NnTensor, VoiceError> {
    let out_sh = broadcast_shape(a.shape(), b.shape())?;
    if matches!(a, NnTensor::I64(_)) && matches!(b, NnTensor::I64(_)) {
        let av = a.to_i64_vec();
        let bv = b.to_i64_vec();
        let dst = broadcast_loop(&av, a.shape(), &bv, b.shape(), &out_sh, |x, y| match op {
            Arith::Add => x.wrapping_add(y),
            Arith::Sub => x.wrapping_sub(y),
            Arith::Mul => x.wrapping_mul(y),
            Arith::Div => {
                if y == 0 || (x == i64::MIN && y == -1) {
                    0
                } else {
                    x.wrapping_div(y)
                }
            }
            Arith::Max => x.max(y),
        });
        return Ok(NnTensor::I64(
            ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ));
    }

    let (as_cow, bs_cow): (Cow<'_, [f32]>, Cow<'_, [f32]>) = match (a, b) {
        (NnTensor::F32(af), NnTensor::F32(bf)) => (f32_cow(af), f32_cow(bf)),
        _ => {
            let af = a.to_f32_owned()?;
            let bf = b.to_f32_owned()?;
            (
                Cow::Owned(af.iter().copied().collect()),
                Cow::Owned(bf.iter().copied().collect()),
            )
        }
    };
    let dst = broadcast_loop(
        &as_cow,
        a.shape(),
        &bs_cow,
        b.shape(),
        &out_sh,
        |x, y| match op {
            Arith::Add => x + y,
            Arith::Sub => x - y,
            Arith::Mul => x * y,
            Arith::Div => x / y,
            Arith::Max => x.max(y),
        },
    );
    Ok(NnTensor::F32(
        ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
            .map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}

fn op_pow(a: &NnTensor, b: &NnTensor) -> Result<NnTensor, VoiceError> {
    let out_sh = broadcast_shape(a.shape(), b.shape())?;
    let af = a.to_f32_owned()?;
    let bf = b.to_f32_owned()?;
    let as_s: Vec<f32> = af.iter().copied().collect();
    let bs_s: Vec<f32> = bf.iter().copied().collect();
    let dst = broadcast_loop(&as_s, a.shape(), &bs_s, b.shape(), &out_sh, f32::powf);
    Ok(NnTensor::F32(
        ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
            .map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}

fn binary_cmp(a: &NnTensor, b: &NnTensor, cmp: Cmp) -> Result<NnTensor, VoiceError> {
    let out_sh = broadcast_shape(a.shape(), b.shape())?;
    let dst = if matches!(a, NnTensor::I64(_) | NnTensor::I32(_))
        && matches!(b, NnTensor::I64(_) | NnTensor::I32(_))
    {
        let av = a.to_i64_vec();
        let bv = b.to_i64_vec();
        broadcast_loop(&av, a.shape(), &bv, b.shape(), &out_sh, |x, y| match cmp {
            Cmp::Eq => x == y,
            Cmp::Le => x <= y,
            Cmp::Ge => x >= y,
        })
    } else {
        let af = a.to_f32_owned()?;
        let bf = b.to_f32_owned()?;
        let av: Vec<f32> = af.iter().copied().collect();
        let bv: Vec<f32> = bf.iter().copied().collect();
        broadcast_loop(&av, a.shape(), &bv, b.shape(), &out_sh, |x, y| match cmp {
            Cmp::Eq => (x - y).abs() < f32::EPSILON,
            Cmp::Le => x <= y,
            Cmp::Ge => x >= y,
        })
    };
    Ok(NnTensor::Bool(
        ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
            .map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}

fn op_where(cond: &NnTensor, x: &NnTensor, y: &NnTensor) -> Result<NnTensor, VoiceError> {
    let xy_sh = broadcast_shape(x.shape(), y.shape())?;
    let out_sh = broadcast_shape(cond.shape(), &xy_sh)?;
    let cb = cond.to_bool_owned();
    let cb_b = crate::pure_nn::ops_shape::broadcast_tensor_to_shape(&NnTensor::Bool(cb), &out_sh)?
        .to_bool_owned();
    let xb = crate::pure_nn::ops_shape::broadcast_tensor_to_shape(x, &out_sh)?;
    let yb = crate::pure_nn::ops_shape::broadcast_tensor_to_shape(y, &out_sh)?;
    if matches!(x, NnTensor::I64(_)) && matches!(y, NnTensor::I64(_)) {
        let xv = xb.to_i64_vec();
        let yv = yb.to_i64_vec();
        let dst: Vec<i64> = cb_b
            .iter()
            .zip(xv.iter().zip(yv.iter()))
            .map(|(&c, (&xi, &yi))| if c { xi } else { yi })
            .collect();
        return Ok(NnTensor::I64(
            ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ));
    }
    let xv = xb.to_f32_owned()?;
    let yv = yb.to_f32_owned()?;
    let dst: Vec<f32> = cb_b
        .iter()
        .zip(xv.iter().zip(yv.iter()))
        .map(|(&c, (&xf, &yf))| if c { xf } else { yf })
        .collect();
    Ok(NnTensor::F32(
        ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
            .map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}

fn op_softmax(x: &NnTensor, ax_i: i64) -> Result<NnTensor, VoiceError> {
    let a = x.as_f32()?;
    let axis = normalize_axis(ax_i, a.ndim())?;
    let mut out = a.clone();
    for mut lane in out.lanes_mut(Axis(axis)) {
        let max_v = lane
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(f32::NEG_INFINITY, f32::max);
        let mut sum = 0.0f32;
        for slot in lane.iter_mut() {
            let e = (*slot - max_v).clamp(-60.0, 0.0).exp();
            *slot = e;
            sum += e;
        }
        if sum > 0.0 {
            for slot in lane.iter_mut() {
                *slot /= sum;
            }
        }
    }
    Ok(NnTensor::F32(out))
}

fn op_reduce(
    x: &NnTensor,
    axes_opt: Option<&[i64]>,
    keepdims: bool,
    is_mean: bool,
) -> Result<NnTensor, VoiceError> {
    let rank = x.rank();
    let mut norm_axes = Vec::new();
    if let Some(ax_list) = axes_opt
        && !ax_list.is_empty()
    {
        for &a in ax_list {
            norm_axes.push(normalize_axis(a, rank)?);
        }
    } else {
        norm_axes.extend(0..rank);
    }
    norm_axes.sort_unstable();
    norm_axes.dedup();

    let in_sh = x.shape();
    let mut out_sh = Vec::new();
    let mut keep_sh = Vec::with_capacity(rank);
    for (i, &d) in in_sh.iter().enumerate() {
        if norm_axes.contains(&i) {
            keep_sh.push(1);
            if keepdims {
                out_sh.push(1);
            }
        } else {
            keep_sh.push(d);
            out_sh.push(d);
        }
    }
    let reduce_count: usize = norm_axes.iter().map(|&ax| in_sh[ax]).product();
    let in_strides = make_standard_strides(in_sh);
    let keep_strides = make_standard_strides(&keep_sh);
    let out_len: usize = out_sh.iter().product::<usize>().max(1);

    let af = x.to_f32_owned()?;
    let src: Vec<f32> = af.iter().copied().collect();
    let mut accum = vec![0.0f64; out_len];

    for (lin, &v) in src.iter().enumerate() {
        let mut rem = lin;
        let mut out_idx = 0usize;
        for d in 0..rank {
            let coord = rem / in_strides[d];
            rem %= in_strides[d];
            if !norm_axes.contains(&d) {
                out_idx += coord * keep_strides[d];
            }
        }
        accum[out_idx] += f64::from(v);
    }
    let div = if is_mean {
        reduce_count.max(1) as f64
    } else {
        1.0
    };
    if matches!(x, NnTensor::I64(_)) && !is_mean {
        let dst: Vec<i64> = accum.into_iter().map(|s| s as i64).collect();
        return Ok(NnTensor::I64(
            ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ));
    }
    let dst: Vec<f32> = accum.into_iter().map(|s| (s / div) as f32).collect();
    Ok(NnTensor::F32(
        ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
            .map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}

fn op_matmul(a: &NnTensor, b: &NnTensor) -> Result<NnTensor, VoiceError> {
    let af = a.as_f32()?;
    let bf = b.as_f32()?;
    let ash = af.shape();
    let bsh = bf.shape();

    if ash.len() == 2 && bsh.len() == 2 {
        if ash[1] != bsh[0] {
            return Err(VoiceError::Inference(format!(
                "MatMul inner dimension mismatch: {ash:?} vs {bsh:?}"
            )));
        }
        let _ = checked_element_count(&[ash[0], bsh[1]])?;
        let a2 = af
            .view()
            .into_dimensionality::<ndarray::Ix2>()
            .map_err(|e| VoiceError::Inference(e.to_string()))?;
        let b2 = bf
            .view()
            .into_dimensionality::<ndarray::Ix2>()
            .map_err(|e| VoiceError::Inference(e.to_string()))?;
        return Ok(NnTensor::F32(a2.dot(&b2).into_dyn()));
    }

    if ash.is_empty() || bsh.is_empty() {
        return Err(VoiceError::Inference(
            "Scalar MatMul unsupported".to_owned(),
        ));
    }

    let a_was_1d = ash.len() == 1;
    let b_was_1d = bsh.len() == 1;
    let a_norm: Vec<usize> = if a_was_1d {
        vec![1, ash[0]]
    } else {
        ash.to_vec()
    };
    let b_norm: Vec<usize> = if b_was_1d {
        vec![bsh[0], 1]
    } else {
        bsh.to_vec()
    };

    let m = a_norm[a_norm.len() - 2];
    let k1 = a_norm[a_norm.len() - 1];
    let k2 = b_norm[b_norm.len() - 2];
    let n = b_norm[b_norm.len() - 1];
    if k1 != k2 {
        return Err(VoiceError::Inference(format!(
            "MatMul inner dimension mismatch: {ash:?} vs {bsh:?}"
        )));
    }

    let a_batch = &a_norm[..a_norm.len() - 2];
    let b_batch = &b_norm[..b_norm.len() - 2];
    let out_batch = broadcast_shape(a_batch, b_batch)?;
    let num_batches: usize = out_batch.iter().product::<usize>().max(1);

    let a_slice = f32_cow(af);
    let b_slice = f32_cow(bf);
    let a_mat_stride = m * k1;
    let b_mat_stride = k1 * n;
    let out_mat_stride = m * n;
    let total_out_elems = num_batches
        .checked_mul(out_mat_stride)
        .filter(|&e| e <= crate::pure_nn::tensor::MAX_TENSOR_ELEMENTS)
        .ok_or_else(|| VoiceError::Inference("Batched MatMul output exceeds bounds".to_owned()))?;

    let a_b_strides_raw = make_standard_strides(a_batch);
    let b_b_strides_raw = make_standard_strides(b_batch);
    let out_b_strides = make_standard_strides(&out_batch);
    let b_rank = out_batch.len();
    let mut a_bst = vec![0usize; b_rank];
    let mut b_bst = vec![0usize; b_rank];
    for i in 0..a_batch.len() {
        a_bst[b_rank - a_batch.len() + i] = if a_batch[i] == 1 {
            0
        } else {
            a_b_strides_raw[i]
        };
    }
    for i in 0..b_batch.len() {
        b_bst[b_rank - b_batch.len() + i] = if b_batch[i] == 1 {
            0
        } else {
            b_b_strides_raw[i]
        };
    }

    let mut out_data = vec![0.0f32; total_out_elems];
    for batch_lin in 0..num_batches {
        let mut rem = batch_lin;
        let mut ai = 0usize;
        let mut bi = 0usize;
        for d in 0..b_rank {
            let c = rem / out_b_strides[d];
            rem %= out_b_strides[d];
            ai += c * a_bst[d];
            bi += c * b_bst[d];
        }
        let a_off = ai * a_mat_stride;
        let b_off = bi * b_mat_stride;
        let out_off = batch_lin * out_mat_stride;
        let a_view = ArrayView2::from_shape((m, k1), &a_slice[a_off..a_off + a_mat_stride])
            .map_err(|e| VoiceError::Inference(e.to_string()))?;
        let b_view = ArrayView2::from_shape((k1, n), &b_slice[b_off..b_off + b_mat_stride])
            .map_err(|e| VoiceError::Inference(e.to_string()))?;
        let mut c_view =
            ArrayViewMut2::from_shape((m, n), &mut out_data[out_off..out_off + out_mat_stride])
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
        general_mat_mul(1.0, &a_view, &b_view, 0.0, &mut c_view);
    }

    let mut final_sh = out_batch;
    if !a_was_1d {
        final_sh.push(m);
    }
    if !b_was_1d {
        final_sh.push(n);
    }
    Ok(NnTensor::F32(
        ArrayD::from_shape_vec(IxDyn(&final_sh), out_data)
            .map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}

fn op_gemm(
    a: &NnTensor,
    b: &NnTensor,
    c: Option<&NnTensor>,
    alpha: f32,
    beta: f32,
    trans_a: bool,
    trans_b: bool,
) -> Result<NnTensor, VoiceError> {
    let af = a
        .as_f32()?
        .view()
        .into_dimensionality::<ndarray::Ix2>()
        .map_err(|e| VoiceError::Inference(e.to_string()))?;
    let bf = b
        .as_f32()?
        .view()
        .into_dimensionality::<ndarray::Ix2>()
        .map_err(|e| VoiceError::Inference(e.to_string()))?;
    let a_op = if trans_a { af.t() } else { af };
    let b_op = if trans_b { bf.t() } else { bf };
    if a_op.ncols() != b_op.nrows() {
        return Err(VoiceError::Inference(format!(
            "Gemm inner dimension mismatch: {} vs {}",
            a_op.ncols(),
            b_op.nrows()
        )));
    }
    let _ = checked_element_count(&[a_op.nrows(), b_op.ncols()])?;
    let mut prod = a_op.dot(&b_op);
    if (alpha - 1.0).abs() > f32::EPSILON {
        prod.mapv_inplace(|v| v * alpha);
    }
    let mut res = NnTensor::F32(prod.into_dyn());
    if let Some(bias) = c {
        let mut bias_scaled = bias.to_f32_owned()?;
        if (beta - 1.0).abs() > f32::EPSILON {
            bias_scaled.mapv_inplace(|v| v * beta);
        }
        res = binary_arith(&res, &NnTensor::F32(bias_scaled), Arith::Add)?;
    }
    Ok(res)
}

struct ConvParams {
    is_1d: bool,
    n: usize,
    c_in: usize,
    in_h: usize,
    in_w: usize,
    c_out: usize,
    c_per_g: usize,
    k_h: usize,
    k_w: usize,
    group: usize,
    s_h: usize,
    s_w: usize,
    d_h: usize,
    d_w: usize,
    p_top: usize,
    p_left: usize,
    out_h: usize,
    out_w: usize,
    out_hw: usize,
    m_per_g: usize,
    patch_len: usize,
    out_elems: usize,
}

fn parse_conv_params(
    x_sh: &[usize],
    w_sh: &[usize],
    attrs: &HashMap<String, OnnxAttribute>,
) -> Result<ConvParams, VoiceError> {
    let is_1d = x_sh.len() == 3 && w_sh.len() == 3;
    let (n, c_in, in_h, in_w) = if is_1d {
        (x_sh[0], x_sh[1], 1usize, x_sh[2])
    } else if x_sh.len() == 4 && w_sh.len() == 4 {
        (x_sh[0], x_sh[1], x_sh[2], x_sh[3])
    } else {
        return Err(VoiceError::Inference(format!(
            "Unsupported Conv shapes X={x_sh:?}, W={w_sh:?}"
        )));
    };
    let (c_out, c_per_g, k_h, k_w) = if is_1d {
        (w_sh[0], w_sh[1], 1usize, w_sh[2])
    } else {
        (w_sh[0], w_sh[1], w_sh[2], w_sh[3])
    };
    if c_per_g == 0 || k_h == 0 || k_w == 0 || c_out == 0 {
        return Err(VoiceError::Inference(format!(
            "Conv weight dims must be non-zero, got {w_sh:?}"
        )));
    }
    let group_raw = attrs.get("group").and_then(|a| a.i).unwrap_or(1);
    if group_raw < 1 {
        return Err(VoiceError::Inference(format!(
            "Invalid Conv group {group_raw}"
        )));
    }
    let group = group_raw as usize;
    if c_in != group.saturating_mul(c_per_g) || !c_out.is_multiple_of(group) {
        return Err(VoiceError::Inference(format!(
            "Conv channel/group mismatch: c_in={c_in}, c_per_g={c_per_g}, c_out={c_out}, group={group}"
        )));
    }

    let strides_raw = attrs
        .get("strides")
        .map(|a| a.ints.as_slice())
        .unwrap_or(&[]);
    let dil_raw = attrs
        .get("dilations")
        .map(|a| a.ints.as_slice())
        .unwrap_or(&[]);
    let pads_raw = attrs.get("pads").map(|a| a.ints.as_slice()).unwrap_or(&[]);
    let (s_h, s_w) = if is_1d {
        (1, strides_raw.first().copied().unwrap_or(1).max(1) as usize)
    } else {
        (
            strides_raw.first().copied().unwrap_or(1).max(1) as usize,
            strides_raw.get(1).copied().unwrap_or(1).max(1) as usize,
        )
    };
    let (d_h, d_w) = if is_1d {
        (1, dil_raw.first().copied().unwrap_or(1).max(1) as usize)
    } else {
        (
            dil_raw.first().copied().unwrap_or(1).max(1) as usize,
            dil_raw.get(1).copied().unwrap_or(1).max(1) as usize,
        )
    };
    let (p_top, p_left, p_bot, p_right) = if is_1d {
        (
            0usize,
            pads_raw.first().copied().unwrap_or(0).max(0) as usize,
            0usize,
            pads_raw.get(1).copied().unwrap_or(0).max(0) as usize,
        )
    } else {
        (
            pads_raw.first().copied().unwrap_or(0).max(0) as usize,
            pads_raw.get(1).copied().unwrap_or(0).max(0) as usize,
            pads_raw.get(2).copied().unwrap_or(0).max(0) as usize,
            pads_raw.get(3).copied().unwrap_or(0).max(0) as usize,
        )
    };

    let eff_kh = (k_h - 1).saturating_mul(d_h) + 1;
    let eff_kw = (k_w - 1).saturating_mul(d_w) + 1;
    let total_h = in_h.saturating_add(p_top).saturating_add(p_bot);
    let total_w = in_w.saturating_add(p_left).saturating_add(p_right);
    if total_h < eff_kh || total_w < eff_kw {
        return Err(VoiceError::Inference(
            "Conv effective kernel larger than padded input".to_owned(),
        ));
    }
    let out_h = (total_h - eff_kh) / s_h + 1;
    let out_w = (total_w - eff_kw) / s_w + 1;
    let out_hw = checked_element_count(&[out_h, out_w])?;
    let m_per_g = c_out / group;
    let patch_len = checked_element_count(&[c_per_g, k_h, k_w])?;
    let _ = checked_element_count(&[patch_len, out_hw])?;
    let out_elems = checked_element_count(&[n, c_out, out_h, out_w])?;

    Ok(ConvParams {
        is_1d,
        n,
        c_in,
        in_h,
        in_w,
        c_out,
        c_per_g,
        k_h,
        k_w,
        group,
        s_h,
        s_w,
        d_h,
        d_w,
        p_top,
        p_left,
        out_h,
        out_w,
        out_hw,
        m_per_g,
        patch_len,
        out_elems,
    })
}

fn op_conv(
    x: &NnTensor,
    w: &NnTensor,
    b: Option<&NnTensor>,
    attrs: &HashMap<String, OnnxAttribute>,
) -> Result<NnTensor, VoiceError> {
    let xf = x.as_f32()?;
    let wf = w.as_f32()?;
    let p = parse_conv_params(xf.shape(), wf.shape(), attrs)?;
    let (
        is_1d,
        n,
        c_in,
        in_h,
        in_w,
        c_out,
        c_per_g,
        k_h,
        k_w,
        group,
        s_h,
        s_w,
        d_h,
        d_w,
        p_top,
        p_left,
        out_h,
        out_w,
        out_hw,
        m_per_g,
        patch_len,
    ) = (
        p.is_1d,
        p.n,
        p.c_in,
        p.in_h,
        p.in_w,
        p.c_out,
        p.c_per_g,
        p.k_h,
        p.k_w,
        p.group,
        p.s_h,
        p.s_w,
        p.d_h,
        p.d_w,
        p.p_top,
        p.p_left,
        p.out_h,
        p.out_w,
        p.out_hw,
        p.m_per_g,
        p.patch_len,
    );

    let x_vec = f32_cow(xf);
    let w_vec = f32_cow(wf);
    let b_vec: Option<Vec<f32>> = match b {
        Some(bt) => {
            let bv: Vec<f32> = bt.to_f32_owned()?.iter().copied().collect();
            if bv.len() < c_out {
                return Err(VoiceError::Inference(format!(
                    "Conv bias length {} smaller than out channels {c_out}",
                    bv.len()
                )));
            }
            Some(bv)
        }
        None => None,
    };

    let mut out_vec = vec![0.0f32; p.out_elems];

    // Fast path for 1D depthwise convolutions (used across all 12 Zipformer2 ConvModules).
    if is_1d && c_per_g == 1 && m_per_g == 1 && group == c_in {
        for bi in 0..n {
            for c in 0..c_out {
                let x_c = &x_vec[(bi * c_in + c) * in_w..(bi * c_in + c + 1) * in_w];
                let w_c = &w_vec[c * k_w..(c + 1) * k_w];
                let out_c = &mut out_vec[(bi * c_out + c) * out_w..(bi * c_out + c + 1) * out_w];
                let bias = b_vec.as_ref().map_or(0.0, |bv| bv[c]);
                for (ow, slot) in out_c.iter_mut().enumerate() {
                    let base = (ow * s_w) as isize - p_left as isize;
                    let mut acc = bias;
                    if base >= 0 && (base as usize) + (k_w - 1) * d_w < in_w {
                        let start = base as usize;
                        if d_w == 1 {
                            for k in 0..k_w {
                                acc += x_c[start + k] * w_c[k];
                            }
                        } else {
                            for k in 0..k_w {
                                acc += x_c[start + k * d_w] * w_c[k];
                            }
                        }
                    } else {
                        for (k, &wk) in w_c.iter().enumerate().take(k_w) {
                            let iw = base + (k * d_w) as isize;
                            if iw >= 0 && iw < in_w as isize {
                                acc += x_c[iw as usize] * wk;
                            }
                        }
                    }
                    *slot = acc;
                }
            }
        }
        return Ok(NnTensor::F32(
            ArrayD::from_shape_vec(IxDyn(&[n, c_out, out_w]), out_vec)
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ));
    }

    let mut col_buf = vec![0.0f32; patch_len * out_hw];

    for bi in 0..n {
        for g in 0..group {
            col_buf.fill(0.0);
            let c_start = g * c_per_g;
            for ic in 0..c_per_g {
                let abs_c = c_start + ic;
                let x_c_off = (bi * c_in + abs_c) * in_h * in_w;
                for kh_i in 0..k_h {
                    for kw_i in 0..k_w {
                        let col_row = (ic * k_h * k_w + kh_i * k_w + kw_i) * out_hw;
                        for oh in 0..out_h {
                            let ih_signed = (oh * s_h + kh_i * d_h) as isize - p_top as isize;
                            if ih_signed < 0 || ih_signed >= in_h as isize {
                                continue;
                            }
                            let ih = ih_signed as usize;
                            for ow in 0..out_w {
                                let iw_signed = (ow * s_w + kw_i * d_w) as isize - p_left as isize;
                                if iw_signed >= 0 && iw_signed < in_w as isize {
                                    col_buf[col_row + oh * out_w + ow] =
                                        x_vec[x_c_off + ih * in_w + iw_signed as usize];
                                }
                            }
                        }
                    }
                }
            }

            let w_off = g * m_per_g * patch_len;
            let w_view = ArrayView2::from_shape(
                (m_per_g, patch_len),
                &w_vec[w_off..w_off + m_per_g * patch_len],
            )
            .map_err(|e| VoiceError::Inference(e.to_string()))?;
            let col_view = ArrayView2::from_shape((patch_len, out_hw), &col_buf)
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            let out_g_off = (bi * c_out + g * m_per_g) * out_hw;
            let mut dst_view = ArrayViewMut2::from_shape(
                (m_per_g, out_hw),
                &mut out_vec[out_g_off..out_g_off + m_per_g * out_hw],
            )
            .map_err(|e| VoiceError::Inference(e.to_string()))?;
            general_mat_mul(1.0, &w_view, &col_view, 0.0, &mut dst_view);
        }

        if let Some(ref bv) = b_vec {
            for (co, &bias) in bv.iter().enumerate().take(c_out) {
                let off = (bi * c_out + co) * out_hw;
                for v in &mut out_vec[off..off + out_hw] {
                    *v += bias;
                }
            }
        }
    }

    let out_sh = if is_1d {
        IxDyn(&[n, c_out, out_w])
    } else {
        IxDyn(&[n, c_out, out_h, out_w])
    };
    Ok(NnTensor::F32(
        ArrayD::from_shape_vec(out_sh, out_vec)
            .map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}

fn op_lstm(
    inputs: &[Option<&NnTensor>],
    attrs: &HashMap<String, OnnxAttribute>,
) -> Result<Vec<NnTensor>, VoiceError> {
    let xf = req(inputs, 0, "LSTM")?.as_f32()?;
    let wf = req(inputs, 1, "LSTM")?.as_f32()?;
    let rf = req(inputs, 2, "LSTM")?.as_f32()?;
    let bf = inputs.get(3).and_then(|o| *o).and_then(|t| t.as_f32().ok());
    let init_h = inputs.get(5).and_then(|o| *o).and_then(|t| t.as_f32().ok());
    let init_c = inputs.get(6).and_then(|o| *o).and_then(|t| t.as_f32().ok());

    let xsh = xf.shape();
    let wsh = wf.shape();
    let rsh = rf.shape();
    if xsh.len() != 3 || wsh.len() != 3 || rsh.len() != 3 {
        return Err(VoiceError::Inference(format!(
            "LSTM expects 3D X/W/R, got {xsh:?}, {wsh:?}, {rsh:?}"
        )));
    }
    let seq_len = xsh[0];
    let batch = xsh[1];
    let in_size = xsh[2];
    let num_dirs = wsh[0];
    let hidden = attrs
        .get("hidden_size")
        .and_then(|a| a.i)
        .filter(|&v| v > 0)
        .map(|v| v as usize)
        .unwrap_or(rsh[2]);
    let gates_dim = 4usize
        .checked_mul(hidden)
        .ok_or_else(|| VoiceError::Inference("LSTM hidden_size overflow".to_owned()))?;
    if num_dirs == 0 || batch == 0 || hidden == 0 {
        return Err(VoiceError::Inference(
            "LSTM dimensions (num_dirs/batch/hidden) must be non-zero".to_owned(),
        ));
    }
    if wsh != [num_dirs, gates_dim, in_size] || rsh != [num_dirs, gates_dim, hidden] {
        return Err(VoiceError::Inference(format!(
            "LSTM weight shape mismatch: W={wsh:?}, R={rsh:?}, expected [{num_dirs},{gates_dim},{in_size}/{hidden}]"
        )));
    }
    let _ = checked_element_count(&[seq_len, num_dirs, batch, hidden])?;

    let x_vec: Vec<f32> = xf.iter().copied().collect();
    let w_vec: Vec<f32> = wf.iter().copied().collect();
    let r_vec: Vec<f32> = rf.iter().copied().collect();
    let b_vec: Vec<f32> = bf
        .map(|a| a.iter().copied().collect())
        .unwrap_or_else(|| vec![0.0; num_dirs * 8 * hidden]);
    if b_vec.len() < num_dirs * 8 * hidden {
        return Err(VoiceError::Inference(
            "LSTM bias tensor shorter than 8*num_dirs*hidden".to_owned(),
        ));
    }

    let mut y_out = vec![0.0f32; seq_len * num_dirs * batch * hidden];
    let mut yh_out: Vec<f32> = init_h
        .map(|a| a.iter().copied().collect())
        .unwrap_or_else(|| vec![0.0f32; num_dirs * batch * hidden]);
    let mut yc_out: Vec<f32> = init_c
        .map(|a| a.iter().copied().collect())
        .unwrap_or_else(|| vec![0.0f32; num_dirs * batch * hidden]);
    if yh_out.len() < num_dirs * batch * hidden || yc_out.len() < num_dirs * batch * hidden {
        return Err(VoiceError::Inference(
            "LSTM initial state tensor smaller than num_dirs*batch*hidden".to_owned(),
        ));
    }
    for dir in 0..num_dirs {
        let w_mat = ndarray::ArrayView2::from_shape(
            (gates_dim, in_size),
            &w_vec[dir * gates_dim * in_size..(dir + 1) * gates_dim * in_size],
        )
        .map_err(|e| VoiceError::Inference(e.to_string()))?;
        let r_mat = ndarray::ArrayView2::from_shape(
            (gates_dim, hidden),
            &r_vec[dir * gates_dim * hidden..(dir + 1) * gates_dim * hidden],
        )
        .map_err(|e| VoiceError::Inference(e.to_string()))?;
        let wb = &b_vec[dir * 8 * hidden..dir * 8 * hidden + gates_dim];
        let rb = &b_vec[dir * 8 * hidden + gates_dim..(dir + 1) * 8 * hidden];

        let mut h_t = Array2::from_shape_vec(
            (batch, hidden),
            yh_out[dir * batch * hidden..(dir + 1) * batch * hidden].to_vec(),
        )
        .map_err(|e| VoiceError::Inference(e.to_string()))?;
        let mut c_t = Array2::from_shape_vec(
            (batch, hidden),
            yc_out[dir * batch * hidden..(dir + 1) * batch * hidden].to_vec(),
        )
        .map_err(|e| VoiceError::Inference(e.to_string()))?;

        for t in 0..seq_len {
            let step_t = if dir == 1 { seq_len - 1 - t } else { t };
            let x_step = ndarray::ArrayView2::from_shape(
                (batch, in_size),
                &x_vec[step_t * batch * in_size..(step_t + 1) * batch * in_size],
            )
            .map_err(|e| VoiceError::Inference(e.to_string()))?;
            let gates = x_step.dot(&w_mat.t()) + h_t.dot(&r_mat.t());

            for b_idx in 0..batch {
                for j in 0..hidden {
                    let gi = gates[[b_idx, j]] + wb[j] + rb[j];
                    let go = gates[[b_idx, hidden + j]] + wb[hidden + j] + rb[hidden + j];
                    let gf =
                        gates[[b_idx, 2 * hidden + j]] + wb[2 * hidden + j] + rb[2 * hidden + j];
                    let gc =
                        gates[[b_idx, 3 * hidden + j]] + wb[3 * hidden + j] + rb[3 * hidden + j];

                    let i_g = 1.0 / (1.0 + (-gi).exp());
                    let o_g = 1.0 / (1.0 + (-go).exp());
                    let f_g = 1.0 / (1.0 + (-gf).exp());
                    let c_cand = gc.tanh();

                    let next_c = f_g * c_t[[b_idx, j]] + i_g * c_cand;
                    let next_h = o_g * next_c.tanh();
                    c_t[[b_idx, j]] = next_c;
                    h_t[[b_idx, j]] = next_h;

                    let y_off = ((step_t * num_dirs + dir) * batch + b_idx) * hidden + j;
                    y_out[y_off] = next_h;
                }
            }
        }

        let h_slice: Vec<f32> = h_t.iter().copied().collect();
        let c_slice: Vec<f32> = c_t.iter().copied().collect();
        yh_out[dir * batch * hidden..(dir + 1) * batch * hidden].copy_from_slice(&h_slice);
        yc_out[dir * batch * hidden..(dir + 1) * batch * hidden].copy_from_slice(&c_slice);
    }

    Ok(vec![
        NnTensor::F32(
            ArrayD::from_shape_vec(IxDyn(&[seq_len, num_dirs, batch, hidden]), y_out)
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ),
        NnTensor::F32(
            ArrayD::from_shape_vec(IxDyn(&[num_dirs, batch, hidden]), yh_out)
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ),
        NnTensor::F32(
            ArrayD::from_shape_vec(IxDyn(&[num_dirs, batch, hidden]), yc_out)
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ),
    ])
}

/// Abramowitz & Stegun 7.1.26 rational approximation for erf(x) (max error < 1.5e-7).
fn erf_f32(x: f32) -> f32 {
    let xd = f64::from(x);
    let sign = if xd < 0.0 { -1.0 } else { 1.0 };
    let ax = xd.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * ax);
    let y = 1.0
        - (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t - 0.284_496_736) * t
            + 0.254_829_592)
            * t
            * (-ax * ax).exp();
    (sign * y) as f32
}

fn op_gelu(x: &NnTensor, attrs: &HashMap<String, OnnxAttribute>) -> Result<NnTensor, VoiceError> {
    let approx = attrs
        .get("approximate")
        .and_then(|a| a.s.as_deref())
        .unwrap_or("none");
    if approx == "tanh" {
        const SQRT_2_OVER_PI: f32 = 0.797_884_6;
        unary_f32(x, |v| {
            let inner = SQRT_2_OVER_PI * (v + 0.044715 * v * v * v);
            0.5 * v * (1.0 + inner.tanh())
        })
    } else {
        const INV_SQRT2: f32 = std::f32::consts::FRAC_1_SQRT_2;
        unary_f32(x, |v| 0.5 * v * (1.0 + erf_f32(v * INV_SQRT2)))
    }
}

fn op_layer_norm(
    x: &NnTensor,
    scale: &NnTensor,
    bias: Option<&NnTensor>,
    attrs: &HashMap<String, OnnxAttribute>,
) -> Result<NnTensor, VoiceError> {
    let xf = x.as_f32()?;
    let sh = xf.shape();
    if sh.is_empty() {
        return Err(VoiceError::Inference(
            "LayerNormalization requires rank >= 1".to_owned(),
        ));
    }
    let axis = normalize_axis(attrs.get("axis").and_then(|a| a.i).unwrap_or(-1), sh.len())?;
    let eps = attrs
        .get("epsilon")
        .and_then(|a| a.f)
        .unwrap_or(1e-5)
        .max(1e-12);
    let norm_len: usize = sh[axis..].iter().product();
    if norm_len == 0 {
        return Err(VoiceError::Inference(
            "LayerNormalization normalized dim is zero".to_owned(),
        ));
    }
    let scale_f = scale.to_f32_owned()?;
    let scale_s: Vec<f32> = scale_f.iter().copied().collect();
    if scale_s.len() < norm_len {
        return Err(VoiceError::Inference(
            "LayerNormalization scale shorter than normalized dim".to_owned(),
        ));
    }
    let bias_s: Option<Vec<f32>> = match bias {
        Some(b) => {
            let bv: Vec<f32> = b.to_f32_owned()?.iter().copied().collect();
            if bv.len() < norm_len {
                return Err(VoiceError::Inference(
                    "LayerNormalization bias shorter than normalized dim".to_owned(),
                ));
            }
            Some(bv)
        }
        None => None,
    };

    let src = f32_cow(xf);
    let mut dst = vec![0.0f32; src.len()];
    for (chunk_idx, src_chunk) in src.chunks_exact(norm_len).enumerate() {
        let mut mean = 0.0f64;
        for &v in src_chunk {
            mean += f64::from(v);
        }
        mean /= norm_len as f64;
        let mut var = 0.0f64;
        for &v in src_chunk {
            let diff = f64::from(v) - mean;
            var += diff * diff;
        }
        let inv_std = 1.0 / ((var / norm_len as f64) + f64::from(eps)).sqrt();
        let off = chunk_idx * norm_len;
        for j in 0..norm_len {
            let norm = (f64::from(src_chunk[j]) - mean) * inv_std;
            let mut val = (norm as f32) * scale_s[j];
            if let Some(ref bs) = bias_s {
                val += bs[j];
            }
            dst[off + j] = val;
        }
    }
    Ok(NnTensor::F32(
        ArrayD::from_shape_vec(IxDyn(sh), dst).map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}

fn op_dequantize_linear(
    x: &NnTensor,
    x_scale: &NnTensor,
    x_zero_point: Option<&NnTensor>,
    attrs: &HashMap<String, OnnxAttribute>,
) -> Result<NnTensor, VoiceError> {
    let sh = x.shape();
    let total = checked_element_count(sh)?;
    let scale_f = x_scale.to_f32_owned()?;
    let scale_s: Vec<f32> = scale_f.iter().copied().collect();
    if scale_s.is_empty() {
        return Err(VoiceError::Inference(
            "DequantizeLinear scale is empty".to_owned(),
        ));
    }
    let zp_s: Vec<f32> = if let Some(zp) = x_zero_point {
        zp.to_f32_owned()?.iter().copied().collect()
    } else {
        vec![0.0]
    };

    let xv = x.to_f32_owned()?;
    let x_raw: Vec<f32> = xv.iter().copied().collect();
    if scale_s.len() == 1 {
        let s = scale_s[0];
        let z = zp_s.first().copied().unwrap_or(0.0);
        let dst: Vec<f32> = x_raw.into_iter().map(|v| (v - z) * s).collect();
        return Ok(NnTensor::F32(
            ArrayD::from_shape_vec(IxDyn(sh), dst)
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ));
    }

    let axis = normalize_axis(attrs.get("axis").and_then(|a| a.i).unwrap_or(1), sh.len())?;
    let axis_dim = sh[axis];
    if scale_s.len() != axis_dim || (zp_s.len() > 1 && zp_s.len() != axis_dim) {
        return Err(VoiceError::Inference(format!(
            "DequantizeLinear per-axis length mismatch: axis_dim={axis_dim}, scale={}",
            scale_s.len()
        )));
    }
    let strides = make_standard_strides(sh);
    let mut dst = vec![0.0f32; total];
    for (lin, slot) in dst.iter_mut().enumerate() {
        let coord = (lin / strides[axis]) % axis_dim;
        let z = if zp_s.len() == 1 {
            zp_s[0]
        } else {
            zp_s[coord]
        };
        *slot = (x_raw[lin] - z) * scale_s[coord];
    }
    Ok(NnTensor::F32(
        ArrayD::from_shape_vec(IxDyn(sh), dst).map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}

fn op_dynamic_quantize_linear(x: &NnTensor) -> Result<Vec<NnTensor>, VoiceError> {
    let xf = x.as_f32()?;
    let sh = xf.shape();
    let raw = f32_cow(xf);
    let mut min_v = 0.0f32;
    let mut max_v = 0.0f32;
    for &v in raw.iter() {
        if v.is_finite() {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
    }
    let scale = ((max_v - min_v) / 255.0).max(1e-8);
    let zp_f = (-min_v / scale).round().clamp(0.0, 255.0);
    let zp = zp_f as u8;
    let inv_scale = 1.0 / scale;
    let q_data: Vec<u8> = raw
        .iter()
        .map(|&v| {
            let finite = if v.is_finite() { v } else { 0.0 };
            (finite * inv_scale + zp_f).round().clamp(0.0, 255.0) as u8
        })
        .collect();

    Ok(vec![
        NnTensor::U8(
            ArrayD::from_shape_vec(IxDyn(sh), q_data)
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ),
        NnTensor::F32(
            ArrayD::from_shape_vec(IxDyn(&[]), vec![scale])
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ),
        NnTensor::U8(
            ArrayD::from_shape_vec(IxDyn(&[]), vec![zp])
                .map_err(|e| VoiceError::Inference(e.to_string()))?,
        ),
    ])
}

fn zero_point_at(zp: &[i32], idx: usize) -> i32 {
    if zp.is_empty() {
        0
    } else if zp.len() == 1 {
        zp[0]
    } else {
        zp.get(idx).copied().unwrap_or(0)
    }
}

fn op_matmul_integer(
    a: &NnTensor,
    b: &NnTensor,
    a_zp: Option<&NnTensor>,
    b_zp: Option<&NnTensor>,
) -> Result<NnTensor, VoiceError> {
    let ash = a.shape();
    let bsh = b.shape();
    if ash.len() < 2 || bsh.len() < 2 {
        return Err(VoiceError::Inference(
            "MatMulInteger requires rank >= 2".to_owned(),
        ));
    }
    let m = ash[ash.len() - 2];
    let k1 = ash[ash.len() - 1];
    let k2 = bsh[bsh.len() - 2];
    let n = bsh[bsh.len() - 1];
    if k1 != k2 {
        return Err(VoiceError::Inference(format!(
            "MatMulInteger inner dim mismatch: {ash:?} vs {bsh:?}"
        )));
    }

    let a_batch = &ash[..ash.len() - 2];
    let b_batch = &bsh[..bsh.len() - 2];
    let out_batch = broadcast_shape(a_batch, b_batch)?;
    let num_batches = out_batch.iter().product::<usize>().max(1);
    let mut out_sh = out_batch.clone();
    out_sh.push(m);
    out_sh.push(n);
    let total_out = checked_element_count(&out_sh)?;

    let a_vec = a.to_i32_vec();
    let b_vec = b.to_i32_vec();
    let a_zp_v = a_zp.map_or_else(Vec::new, NnTensor::to_i32_vec);
    let b_zp_v = b_zp.map_or_else(Vec::new, NnTensor::to_i32_vec);

    let a_mat = m * k1;
    let b_mat = k1 * n;
    let out_mat = m * n;
    let a_b_strides_raw = make_standard_strides(a_batch);
    let b_b_strides_raw = make_standard_strides(b_batch);
    let out_b_strides = make_standard_strides(&out_batch);
    let b_rank = out_batch.len();
    let mut a_bst = vec![0usize; b_rank];
    let mut b_bst = vec![0usize; b_rank];
    for i in 0..a_batch.len() {
        a_bst[b_rank - a_batch.len() + i] = if a_batch[i] == 1 {
            0
        } else {
            a_b_strides_raw[i]
        };
    }
    for i in 0..b_batch.len() {
        b_bst[b_rank - b_batch.len() + i] = if b_batch[i] == 1 {
            0
        } else {
            b_b_strides_raw[i]
        };
    }

    let mut out = vec![0i32; total_out];
    for batch_lin in 0..num_batches {
        let mut rem = batch_lin;
        let mut ai = 0usize;
        let mut bi = 0usize;
        for d in 0..b_rank {
            let c = rem / out_b_strides[d];
            rem %= out_b_strides[d];
            ai += c * a_bst[d];
            bi += c * b_bst[d];
        }
        let a_off = ai * a_mat;
        let b_off = bi * b_mat;
        let o_off = batch_lin * out_mat;
        for r in 0..m {
            let az = zero_point_at(&a_zp_v, r);
            for col in 0..n {
                let bz = zero_point_at(&b_zp_v, col);
                let mut acc = 0i32;
                for kk in 0..k1 {
                    let av = a_vec[a_off + r * k1 + kk].wrapping_sub(az);
                    let bv = b_vec[b_off + kk * n + col].wrapping_sub(bz);
                    acc = acc.wrapping_add(av.wrapping_mul(bv));
                }
                out[o_off + r * n + col] = acc;
            }
        }
    }
    Ok(NnTensor::I32(
        ArrayD::from_shape_vec(IxDyn(&out_sh), out)
            .map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}

fn op_conv_integer(
    x: &NnTensor,
    w: &NnTensor,
    x_zp: Option<&NnTensor>,
    w_zp: Option<&NnTensor>,
    attrs: &HashMap<String, OnnxAttribute>,
) -> Result<NnTensor, VoiceError> {
    let p = parse_conv_params(x.shape(), w.shape(), attrs)?;
    let x_vec = x.to_i32_vec();
    let w_vec = w.to_i32_vec();
    let xz = x_zp
        .and_then(|t| t.to_i32_vec().first().copied())
        .unwrap_or(0);
    let wz_vec = w_zp.map_or_else(Vec::new, NnTensor::to_i32_vec);

    let mut out_vec = vec![0i32; p.out_elems];
    for bi in 0..p.n {
        for g in 0..p.group {
            for co_g in 0..p.m_per_g {
                let co = g * p.m_per_g + co_g;
                let wz = zero_point_at(&wz_vec, co);
                for oh in 0..p.out_h {
                    for ow in 0..p.out_w {
                        let mut acc = 0i32;
                        for ic in 0..p.c_per_g {
                            let abs_c = g * p.c_per_g + ic;
                            for kh_i in 0..p.k_h {
                                let ih_signed =
                                    (oh * p.s_h + kh_i * p.d_h) as isize - p.p_top as isize;
                                if ih_signed < 0 || ih_signed >= p.in_h as isize {
                                    continue;
                                }
                                let ih = ih_signed as usize;
                                for kw_i in 0..p.k_w {
                                    let iw_signed =
                                        (ow * p.s_w + kw_i * p.d_w) as isize - p.p_left as isize;
                                    if iw_signed < 0 || iw_signed >= p.in_w as isize {
                                        continue;
                                    }
                                    let x_off = ((bi * p.c_in + abs_c) * p.in_h + ih) * p.in_w
                                        + iw_signed as usize;
                                    let w_off =
                                        ((co * p.c_per_g + ic) * p.k_h + kh_i) * p.k_w + kw_i;
                                    acc = acc.wrapping_add(
                                        x_vec[x_off]
                                            .wrapping_sub(xz)
                                            .wrapping_mul(w_vec[w_off].wrapping_sub(wz)),
                                    );
                                }
                            }
                        }
                        let out_idx = ((bi * p.c_out + co) * p.out_h + oh) * p.out_w + ow;
                        out_vec[out_idx] = acc;
                    }
                }
            }
        }
    }
    let out_sh = if p.is_1d {
        IxDyn(&[p.n, p.c_out, p.out_w])
    } else {
        IxDyn(&[p.n, p.c_out, p.out_h, p.out_w])
    };
    Ok(NnTensor::I32(
        ArrayD::from_shape_vec(out_sh, out_vec)
            .map_err(|e| VoiceError::Inference(e.to_string()))?,
    ))
}
