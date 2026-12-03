use std::borrow::Cow;
use std::collections::HashMap;

use ndarray::{linalg::general_mat_mul, Array2, ArrayD, ArrayView2, ArrayViewMut2, Axis, IxDyn};

use crate::error::VoiceError;
use crate::pure_nn::ops_shape::req;
use crate::pure_nn::proto::{OnnxAttribute, OnnxDtype};
use crate::pure_nn::tensor::{broadcast_shape, make_standard_strides, normalize_axis, NnTensor};

pub fn exec_math_or_nn(
    op: &str,
    inputs: &[Option<&NnTensor>],
    attrs: &HashMap<String, OnnxAttribute>,
) -> Result<Option<Vec<NnTensor>>, VoiceError> {
    let out = match op {
        "Add" => vec![binary_arith(req(inputs, 0, op)?, req(inputs, 1, op)?, Arith::Add)?],
        "Sub" => vec![binary_arith(req(inputs, 0, op)?, req(inputs, 1, op)?, Arith::Sub)?],
        "Mul" => vec![binary_arith(req(inputs, 0, op)?, req(inputs, 1, op)?, Arith::Mul)?],
        "Div" => vec![binary_arith(req(inputs, 0, op)?, req(inputs, 1, op)?, Arith::Div)?],
        "Max" => vec![binary_arith(req(inputs, 0, op)?, req(inputs, 1, op)?, Arith::Max)?],
        "Pow" => vec![op_pow(req(inputs, 0, op)?, req(inputs, 1, op)?)?],

        "Equal" => vec![binary_cmp(req(inputs, 0, op)?, req(inputs, 1, op)?, Cmp::Eq)?],
        "LessOrEqual" => vec![binary_cmp(req(inputs, 0, op)?, req(inputs, 1, op)?, Cmp::Le)?],
        "GreaterOrEqual" => vec![binary_cmp(req(inputs, 0, op)?, req(inputs, 1, op)?, Cmp::Ge)?],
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
        "Sigmoid" => vec![unary_f32(req(inputs, 0, op)?, |v| 1.0 / (1.0 + (-v).exp()))?],
        "Tanh" => vec![unary_f32(req(inputs, 0, op)?, f32::tanh)?],
        "Relu" => vec![unary_f32(req(inputs, 0, op)?, |v| v.max(0.0))?],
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
                    return Err(VoiceError::Inference("Clip unsupported on Bool tensor".to_owned()));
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
    if a_sh == out_sh && !out_sh.is_empty() && b.len() == *out_sh.last().unwrap_or(&0) && !b.is_empty() {
        let d = b.len();
        let mut dst = Vec::with_capacity(out_len);
        for chunk in a.chunks_exact(d) {
            for (&x, &y) in chunk.iter().zip(b.iter()) {
                dst.push(f(x, y));
            }
        }
        return dst;
    }
    if b_sh == out_sh && !out_sh.is_empty() && a.len() == *out_sh.last().unwrap_or(&0) && !a.is_empty() {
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
            Arith::Add => x + y,
            Arith::Sub => x - y,
            Arith::Mul => x * y,
            Arith::Div => {
                if y == 0 {
                    0
                } else {
                    x / y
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
    let dst = broadcast_loop(&as_cow, a.shape(), &bs_cow, b.shape(), &out_sh, |x, y| match op {
        Arith::Add => x + y,
        Arith::Sub => x - y,
        Arith::Mul => x * y,
        Arith::Div => x / y,
        Arith::Max => x.max(y),
    });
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
    let div = if is_mean { reduce_count.max(1) as f64 } else { 1.0 };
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
        return Err(VoiceError::Inference("Scalar MatMul unsupported".to_owned()));
    }

    let a_was_1d = ash.len() == 1;
    let b_was_1d = bsh.len() == 1;
    let a_norm: Vec<usize> = if a_was_1d { vec![1, ash[0]] } else { ash.to_vec() };
    let b_norm: Vec<usize> = if b_was_1d { vec![bsh[0], 1] } else { bsh.to_vec() };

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

    let a_b_strides_raw = make_standard_strides(a_batch);
    let b_b_strides_raw = make_standard_strides(b_batch);
    let out_b_strides = make_standard_strides(&out_batch);
    let b_rank = out_batch.len();
    let mut a_bst = vec![0usize; b_rank];
    let mut b_bst = vec![0usize; b_rank];
    for i in 0..a_batch.len() {
        a_bst[b_rank - a_batch.len() + i] = if a_batch[i] == 1 { 0 } else { a_b_strides_raw[i] };
    }
    for i in 0..b_batch.len() {
        b_bst[b_rank - b_batch.len() + i] = if b_batch[i] == 1 { 0 } else { b_b_strides_raw[i] };
    }

    let mut out_data = vec![0.0f32; num_batches * out_mat_stride];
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

fn op_conv(
    x: &NnTensor,
    w: &NnTensor,
    b: Option<&NnTensor>,
    attrs: &HashMap<String, OnnxAttribute>,
) -> Result<NnTensor, VoiceError> {
    let xf = x.as_f32()?;
    let wf = w.as_f32()?;
    let x_sh = xf.shape();
    let w_sh = wf.shape();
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

    let group = attrs.get("group").and_then(|a| a.i).unwrap_or(1).max(1) as usize;
    let strides_raw = attrs.get("strides").map(|a| a.ints.as_slice()).unwrap_or(&[]);
    let dil_raw = attrs.get("dilations").map(|a| a.ints.as_slice()).unwrap_or(&[]);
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

    let eff_kh = (k_h - 1) * d_h + 1;
    let eff_kw = (k_w - 1) * d_w + 1;
    let out_h = (in_h + p_top + p_bot).saturating_sub(eff_kh) / s_h + 1;
    let out_w = (in_w + p_left + p_right).saturating_sub(eff_kw) / s_w + 1;
    let out_hw = out_h * out_w;
    let m_per_g = c_out / group;
    let patch_len = c_per_g * k_h * k_w;

    let x_vec = f32_cow(xf);
    let w_vec = f32_cow(wf);
    let b_vec: Option<Vec<f32>> = b
        .and_then(|bt| bt.to_f32_owned().ok())
        .map(|a| a.iter().copied().collect());

    let mut out_vec = vec![0.0f32; n * c_out * out_hw];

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
    let seq_len = xsh[0];
    let batch = xsh[1];
    let in_size = xsh[2];
    let num_dirs = wf.shape()[0];
    let hidden = attrs
        .get("hidden_size")
        .and_then(|a| a.i)
        .map(|v| v as usize)
        .unwrap_or_else(|| rf.shape()[2]);

    let x_vec: Vec<f32> = xf.iter().copied().collect();
    let w_vec: Vec<f32> = wf.iter().copied().collect();
    let r_vec: Vec<f32> = rf.iter().copied().collect();
    let b_vec: Vec<f32> = bf
        .map(|a| a.iter().copied().collect())
        .unwrap_or_else(|| vec![0.0; num_dirs * 8 * hidden]);

    let mut y_out = vec![0.0f32; seq_len * num_dirs * batch * hidden];
    let mut yh_out = init_h
        .map(|a| a.iter().copied().collect())
        .unwrap_or_else(|| vec![0.0f32; num_dirs * batch * hidden]);
    let mut yc_out = init_c
        .map(|a| a.iter().copied().collect())
        .unwrap_or_else(|| vec![0.0f32; num_dirs * batch * hidden]);

    let gates_dim = 4 * hidden;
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
                    let gf = gates[[b_idx, 2 * hidden + j]] + wb[2 * hidden + j] + rb[2 * hidden + j];
                    let gc = gates[[b_idx, 3 * hidden + j]] + wb[3 * hidden + j] + rb[3 * hidden + j];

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
