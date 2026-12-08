use std::borrow::Cow;
use std::collections::HashMap;

use ndarray::{ArrayD, IxDyn, Slice};

use crate::error::VoiceError;
use crate::pure_nn::proto::OnnxAttribute;
use crate::pure_nn::tensor::{
    MAX_TENSOR_ELEMENTS, NnTensor, broadcast_shape, checked_element_count, make_standard_strides,
    normalize_axis,
};

pub fn exec_shape_op(
    op: &str,
    inputs: &[Option<&NnTensor>],
    attrs: &HashMap<String, OnnxAttribute>,
) -> Result<Option<Vec<NnTensor>>, VoiceError> {
    let out = match op {
        "Identity" => {
            let x = req(inputs, 0, op)?;
            vec![x.clone()]
        }
        "Shape" => {
            let x = req(inputs, 0, op)?;
            let dims: Vec<i64> = x.shape().iter().map(|&d| d as i64).collect();
            let arr = ArrayD::from_shape_vec(IxDyn(&[dims.len()]), dims)
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            vec![NnTensor::I64(arr)]
        }
        "Size" => {
            let x = req(inputs, 0, op)?;
            let arr = ArrayD::from_shape_vec(IxDyn(&[]), vec![x.len() as i64])
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            vec![NnTensor::I64(arr)]
        }
        "ConstantOfShape" => {
            let shape_t = req(inputs, 0, op)?;
            let mut dims = Vec::new();
            for d in shape_t.to_i64_vec() {
                if d < 0 {
                    return Err(VoiceError::Inference(format!(
                        "Negative ConstantOfShape dim {d}"
                    )));
                }
                dims.push(usize::try_from(d).map_err(|_| {
                    VoiceError::Inference(format!("ConstantOfShape dim overflow: {d}"))
                })?);
            }
            let _ = checked_element_count(&dims)?;
            let val = if let Some(t) = attrs.get("value").and_then(|a| a.t.as_ref()) {
                NnTensor::from_proto(t)?
            } else {
                NnTensor::F32(ArrayD::from_elem(IxDyn(&[1]), 0.0f32))
            };
            let res = match val {
                NnTensor::F32(a) => {
                    let fill = a.iter().copied().next().unwrap_or(0.0);
                    NnTensor::F32(ArrayD::from_elem(IxDyn(&dims), fill))
                }
                NnTensor::I64(a) => {
                    let fill = a.iter().copied().next().unwrap_or(0);
                    NnTensor::I64(ArrayD::from_elem(IxDyn(&dims), fill))
                }
                NnTensor::I32(a) => {
                    let fill = a.iter().copied().next().unwrap_or(0);
                    NnTensor::I32(ArrayD::from_elem(IxDyn(&dims), fill))
                }
                NnTensor::Bool(a) => {
                    let fill = a.iter().copied().next().unwrap_or(false);
                    NnTensor::Bool(ArrayD::from_elem(IxDyn(&dims), fill))
                }
                NnTensor::I8(a) => {
                    let fill = a.iter().copied().next().unwrap_or(0);
                    NnTensor::I8(ArrayD::from_elem(IxDyn(&dims), fill))
                }
                NnTensor::U8(a) => {
                    let fill = a.iter().copied().next().unwrap_or(0);
                    NnTensor::U8(ArrayD::from_elem(IxDyn(&dims), fill))
                }
            };
            vec![res]
        }
        "Range" => vec![op_range(
            req(inputs, 0, op)?,
            req(inputs, 1, op)?,
            req(inputs, 2, op)?,
        )?],
        "Reshape" => {
            let data = req(inputs, 0, op)?;
            let shape_t = req(inputs, 1, op)?;
            let allowzero = attrs.get("allowzero").and_then(|a| a.i).unwrap_or(0) != 0;
            vec![op_reshape(data, &shape_t.to_i64_vec(), allowzero)?]
        }
        "Transpose" => {
            let data = req(inputs, 0, op)?;
            let perm = attrs.get("perm").map(|a| a.ints.as_slice());
            vec![op_transpose(data, perm)?]
        }
        "Unsqueeze" => {
            let data = req(inputs, 0, op)?;
            let axes = if let Some(ax_t) = inputs.get(1).and_then(|o| *o) {
                ax_t.to_i64_vec()
            } else {
                attrs
                    .get("axes")
                    .map(|a| a.ints.clone())
                    .unwrap_or_default()
            };
            vec![op_unsqueeze(data, &axes)?]
        }
        "Squeeze" => {
            let data = req(inputs, 0, op)?;
            let axes = inputs
                .get(1)
                .and_then(|o| *o)
                .map(NnTensor::to_i64_vec)
                .or_else(|| attrs.get("axes").map(|a| a.ints.clone()));
            vec![op_squeeze(data, axes.as_deref())?]
        }
        "Concat" => {
            let axis = attrs.get("axis").and_then(|a| a.i).unwrap_or(0);
            let mut tensors = Vec::new();
            for item in inputs.iter().flatten() {
                tensors.push(*item);
            }
            vec![op_concat(&tensors, axis)?]
        }
        "Expand" => {
            let data = req(inputs, 0, op)?;
            let shape_t = req(inputs, 1, op)?;
            vec![op_expand(data, &shape_t.to_i64_vec())?]
        }
        "Tile" => {
            let data = req(inputs, 0, op)?;
            let repeats = req(inputs, 1, op)?.to_i64_vec();
            vec![op_tile(data, &repeats)?]
        }
        "Gather" => {
            let data = req(inputs, 0, op)?;
            let indices = req(inputs, 1, op)?;
            let axis = attrs.get("axis").and_then(|a| a.i).unwrap_or(0);
            vec![op_gather(data, indices, axis)?]
        }
        "GatherElements" => {
            let data = req(inputs, 0, op)?;
            let indices = req(inputs, 1, op)?;
            let axis = attrs.get("axis").and_then(|a| a.i).unwrap_or(0);
            vec![op_gather_elements(data, indices, axis)?]
        }
        "Slice" => {
            let data = req(inputs, 0, op)?;
            let starts = req(inputs, 1, op)?.to_i64_vec();
            let ends = req(inputs, 2, op)?.to_i64_vec();
            let axes = inputs.get(3).and_then(|o| *o).map(NnTensor::to_i64_vec);
            let steps = inputs.get(4).and_then(|o| *o).map(NnTensor::to_i64_vec);
            vec![op_slice(
                data,
                &starts,
                &ends,
                axes.as_deref(),
                steps.as_deref(),
            )?]
        }
        "Pad" => {
            let data = req(inputs, 0, op)?;
            let pads = req(inputs, 1, op)?.to_i64_vec();
            let const_val = inputs.get(2).and_then(|o| *o);
            let mode = attrs
                .get("mode")
                .and_then(|a| a.s.as_deref())
                .unwrap_or("constant");
            vec![op_pad(data, &pads, const_val, mode)?]
        }
        _ => return Ok(None),
    };
    Ok(Some(out))
}

pub fn req<'a>(
    inputs: &[Option<&'a NnTensor>],
    idx: usize,
    op: &str,
) -> Result<&'a NnTensor, VoiceError> {
    inputs
        .get(idx)
        .and_then(|o| *o)
        .ok_or_else(|| VoiceError::Inference(format!("Missing input #{idx} for {op}")))
}

fn op_range(start: &NnTensor, limit: &NnTensor, delta: &NnTensor) -> Result<NnTensor, VoiceError> {
    match start {
        NnTensor::F32(s) => {
            let a = s.iter().copied().next().unwrap_or(0.0);
            let l = limit.to_f32_owned()?.iter().copied().next().unwrap_or(0.0);
            let d = delta.to_f32_owned()?.iter().copied().next().unwrap_or(1.0);
            if d == 0.0 || !a.is_finite() || !l.is_finite() || !d.is_finite() {
                return Err(VoiceError::Inference(
                    "Invalid Range scalar bound or zero delta".to_owned(),
                ));
            }
            let steps_f = ((l - a) / d).ceil();
            if !steps_f.is_finite() || steps_f > (MAX_TENSOR_ELEMENTS as f32) {
                return Err(VoiceError::Inference(
                    "Range element count exceeds MAX_TENSOR_ELEMENTS".to_owned(),
                ));
            }
            let n = steps_f.max(0.0) as usize;
            if n > MAX_TENSOR_ELEMENTS {
                return Err(VoiceError::Inference(
                    "Range element count exceeds MAX_TENSOR_ELEMENTS".to_owned(),
                ));
            }
            let data: Vec<f32> = (0..n).map(|k| a + (k as f32) * d).collect();
            let arr = ArrayD::from_shape_vec(IxDyn(&[data.len()]), data)
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            Ok(NnTensor::F32(arr))
        }
        NnTensor::I64(_) | NnTensor::I32(_) => {
            let a = start.to_i64_vec().first().copied().unwrap_or(0);
            let l = limit.to_i64_vec().first().copied().unwrap_or(0);
            let d = delta.to_i64_vec().first().copied().unwrap_or(1);
            if d == 0 {
                return Err(VoiceError::Inference(
                    "Range integer delta cannot be zero".to_owned(),
                ));
            }
            let mut data = Vec::new();
            let mut cur = a;
            while (d > 0 && cur < l) || (d < 0 && cur > l) {
                if data.len() >= MAX_TENSOR_ELEMENTS {
                    return Err(VoiceError::Inference(
                        "Integer Range exceeded MAX_TENSOR_ELEMENTS".to_owned(),
                    ));
                }
                data.push(cur);
                let Some(next) = cur.checked_add(d) else {
                    break;
                };
                cur = next;
            }
            let is_i32 = matches!(start, NnTensor::I32(_));
            if is_i32 {
                let d32: Vec<i32> = data.into_iter().map(|v| v as i32).collect();
                let arr = ArrayD::from_shape_vec(IxDyn(&[d32.len()]), d32)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?;
                Ok(NnTensor::I32(arr))
            } else {
                let arr = ArrayD::from_shape_vec(IxDyn(&[data.len()]), data)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?;
                Ok(NnTensor::I64(arr))
            }
        }
        _ => Err(VoiceError::Inference("Unsupported Range dtype".to_owned())),
    }
}

fn op_reshape(data: &NnTensor, spec: &[i64], allowzero: bool) -> Result<NnTensor, VoiceError> {
    let total = data.len();
    let in_shape = data.shape();
    let mut target = vec![0usize; spec.len()];
    let mut neg_idx: Option<usize> = None;
    let mut known_prod = 1usize;

    for (i, &dim) in spec.iter().enumerate() {
        if dim == -1 {
            if neg_idx.is_some() {
                return Err(VoiceError::Inference(
                    "Multiple -1 dims in Reshape".to_owned(),
                ));
            }
            neg_idx = Some(i);
        } else if dim == 0 && !allowzero {
            let copied = *in_shape.get(i).ok_or_else(|| {
                VoiceError::Inference(format!("Reshape 0-dim out of range: {spec:?}"))
            })?;
            target[i] = copied;
            known_prod = known_prod.saturating_mul(copied);
        } else if dim < 0 {
            return Err(VoiceError::Inference(format!("Invalid Reshape dim {dim}")));
        } else {
            let d = dim as usize;
            target[i] = d;
            known_prod = known_prod.saturating_mul(d);
        }
    }
    if let Some(idx) = neg_idx {
        if known_prod == 0 {
            target[idx] = 0;
        } else {
            if !total.is_multiple_of(known_prod) {
                return Err(VoiceError::Inference(format!(
                    "Cannot reshape {total} elements into {spec:?}"
                )));
            }
            target[idx] = total / known_prod;
        }
    }

    let dyn_sh = IxDyn(&target);
    match data {
        NnTensor::F32(a) => {
            let v = match a.as_slice() {
                Some(s) => s.to_vec(),
                None => a.iter().copied().collect(),
            };
            let arr = ArrayD::from_shape_vec(dyn_sh, v)
                .map_err(|e| VoiceError::Inference(format!("Reshape f32 failed: {e}")))?;
            Ok(NnTensor::F32(arr))
        }
        NnTensor::I64(a) => {
            let v = match a.as_slice() {
                Some(s) => s.to_vec(),
                None => a.iter().copied().collect(),
            };
            let arr = ArrayD::from_shape_vec(dyn_sh, v)
                .map_err(|e| VoiceError::Inference(format!("Reshape i64 failed: {e}")))?;
            Ok(NnTensor::I64(arr))
        }
        NnTensor::I32(a) => {
            let v = match a.as_slice() {
                Some(s) => s.to_vec(),
                None => a.iter().copied().collect(),
            };
            let arr = ArrayD::from_shape_vec(dyn_sh, v)
                .map_err(|e| VoiceError::Inference(format!("Reshape i32 failed: {e}")))?;
            Ok(NnTensor::I32(arr))
        }
        NnTensor::Bool(a) => {
            let v = match a.as_slice() {
                Some(s) => s.to_vec(),
                None => a.iter().copied().collect(),
            };
            let arr = ArrayD::from_shape_vec(dyn_sh, v)
                .map_err(|e| VoiceError::Inference(format!("Reshape bool failed: {e}")))?;
            Ok(NnTensor::Bool(arr))
        }
        NnTensor::I8(a) => {
            let v = match a.as_slice() {
                Some(s) => s.to_vec(),
                None => a.iter().copied().collect(),
            };
            let arr = ArrayD::from_shape_vec(dyn_sh, v)
                .map_err(|e| VoiceError::Inference(format!("Reshape i8 failed: {e}")))?;
            Ok(NnTensor::I8(arr))
        }
        NnTensor::U8(a) => {
            let v = match a.as_slice() {
                Some(s) => s.to_vec(),
                None => a.iter().copied().collect(),
            };
            let arr = ArrayD::from_shape_vec(dyn_sh, v)
                .map_err(|e| VoiceError::Inference(format!("Reshape u8 failed: {e}")))?;
            Ok(NnTensor::U8(arr))
        }
    }
}

fn op_transpose(data: &NnTensor, perm_opt: Option<&[i64]>) -> Result<NnTensor, VoiceError> {
    let rank = data.rank();
    let perm: Vec<usize> = if let Some(p) = perm_opt {
        if p.len() != rank {
            return Err(VoiceError::Inference(
                "Invalid Transpose permutation length".to_owned(),
            ));
        }
        let mut seen = vec![false; rank];
        let mut validated = Vec::with_capacity(rank);
        for &ax in p {
            if ax < 0 || (ax as usize) >= rank {
                return Err(VoiceError::Inference(format!(
                    "Transpose axis {ax} out of bounds for rank {rank}"
                )));
            }
            let idx = ax as usize;
            if seen[idx] {
                return Err(VoiceError::Inference(format!(
                    "Duplicate axis {idx} in Transpose permutation"
                )));
            }
            seen[idx] = true;
            validated.push(idx);
        }
        validated
    } else {
        (0..rank).rev().collect()
    };
    Ok(match data {
        NnTensor::F32(a) => NnTensor::F32(
            a.view()
                .permuted_axes(perm)
                .as_standard_layout()
                .into_owned(),
        ),
        NnTensor::I64(a) => NnTensor::I64(
            a.view()
                .permuted_axes(perm)
                .as_standard_layout()
                .into_owned(),
        ),
        NnTensor::I32(a) => NnTensor::I32(
            a.view()
                .permuted_axes(perm)
                .as_standard_layout()
                .into_owned(),
        ),
        NnTensor::Bool(a) => NnTensor::Bool(
            a.view()
                .permuted_axes(perm)
                .as_standard_layout()
                .into_owned(),
        ),
        NnTensor::I8(a) => NnTensor::I8(
            a.view()
                .permuted_axes(perm)
                .as_standard_layout()
                .into_owned(),
        ),
        NnTensor::U8(a) => NnTensor::U8(
            a.view()
                .permuted_axes(perm)
                .as_standard_layout()
                .into_owned(),
        ),
    })
}

fn op_unsqueeze(data: &NnTensor, axes: &[i64]) -> Result<NnTensor, VoiceError> {
    let out_rank = data.rank() + axes.len();
    let mut norm_axes = Vec::with_capacity(axes.len());
    for &ax in axes {
        norm_axes.push(normalize_axis(ax, out_rank)?);
    }
    norm_axes.sort_unstable();
    if norm_axes.windows(2).any(|w| w[0] == w[1]) {
        return Err(VoiceError::Inference(
            "Duplicate axis in Unsqueeze".to_owned(),
        ));
    }
    let mut new_shape = Vec::with_capacity(out_rank);
    let mut src_i = 0usize;
    let in_sh = data.shape();
    for pos in 0..out_rank {
        if norm_axes.contains(&pos) {
            new_shape.push(1);
        } else {
            let dim = *in_sh.get(src_i).ok_or_else(|| {
                VoiceError::Inference("Unsqueeze shape invariant mismatch".to_owned())
            })?;
            new_shape.push(dim);
            src_i += 1;
        }
    }
    let spec: Vec<i64> = new_shape.into_iter().map(|d| d as i64).collect();
    op_reshape(data, &spec, true)
}

fn op_squeeze(data: &NnTensor, axes: Option<&[i64]>) -> Result<NnTensor, VoiceError> {
    let in_sh = data.shape();
    let mut drop_set = Vec::new();
    if let Some(ax_list) = axes {
        for &ax in ax_list {
            drop_set.push(normalize_axis(ax, in_sh.len())?);
        }
    } else {
        for (i, &d) in in_sh.iter().enumerate() {
            if d == 1 {
                drop_set.push(i);
            }
        }
    }
    let new_shape: Vec<i64> = in_sh
        .iter()
        .enumerate()
        .filter(|(i, _)| !drop_set.contains(i))
        .map(|(_, &d)| d as i64)
        .collect();
    op_reshape(data, &new_shape, true)
}

fn op_concat(tensors: &[&NnTensor], axis_i64: i64) -> Result<NnTensor, VoiceError> {
    let first = tensors
        .first()
        .ok_or_else(|| VoiceError::Inference("Empty Concat inputs".to_owned()))?;
    let axis = normalize_axis(axis_i64, first.rank())?;
    if tensors.len() == 1 {
        return Ok((*first).clone());
    }
    match first {
        NnTensor::F32(_) => {
            let mut views = Vec::with_capacity(tensors.len());
            for t in tensors {
                views.push(t.as_f32()?.view());
            }
            let out = ndarray::concatenate(ndarray::Axis(axis), &views)
                .map_err(|e| VoiceError::Inference(format!("Concat f32 error: {e}")))?;
            Ok(NnTensor::F32(out))
        }
        NnTensor::I64(_) => {
            let owned: Vec<ArrayD<i64>> = tensors.iter().map(|t| t.to_i64_owned()).collect();
            let views: Vec<_> = owned.iter().map(|a| a.view()).collect();
            let out = ndarray::concatenate(ndarray::Axis(axis), &views)
                .map_err(|e| VoiceError::Inference(format!("Concat i64 error: {e}")))?;
            Ok(NnTensor::I64(out))
        }
        NnTensor::I32(_) => {
            let owned: Vec<ArrayD<i32>> = tensors.iter().map(|t| t.to_i32_owned()).collect();
            let views: Vec<_> = owned.iter().map(|a| a.view()).collect();
            let out = ndarray::concatenate(ndarray::Axis(axis), &views)
                .map_err(|e| VoiceError::Inference(format!("Concat i32 error: {e}")))?;
            Ok(NnTensor::I32(out))
        }
        NnTensor::Bool(_) => {
            let owned: Vec<ArrayD<bool>> = tensors.iter().map(|t| t.to_bool_owned()).collect();
            let views: Vec<_> = owned.iter().map(|a| a.view()).collect();
            let out = ndarray::concatenate(ndarray::Axis(axis), &views)
                .map_err(|e| VoiceError::Inference(format!("Concat bool error: {e}")))?;
            Ok(NnTensor::Bool(out))
        }
        NnTensor::I8(_) => {
            let owned: Vec<ArrayD<i8>> = tensors
                .iter()
                .map(|t| t.to_i32_owned().mapv(|v| v as i8))
                .collect();
            let views: Vec<_> = owned.iter().map(|a| a.view()).collect();
            let out = ndarray::concatenate(ndarray::Axis(axis), &views)
                .map_err(|e| VoiceError::Inference(format!("Concat i8 error: {e}")))?;
            Ok(NnTensor::I8(out))
        }
        NnTensor::U8(_) => {
            let owned: Vec<ArrayD<u8>> = tensors
                .iter()
                .map(|t| t.to_i32_owned().mapv(|v| v as u8))
                .collect();
            let views: Vec<_> = owned.iter().map(|a| a.view()).collect();
            let out = ndarray::concatenate(ndarray::Axis(axis), &views)
                .map_err(|e| VoiceError::Inference(format!("Concat u8 error: {e}")))?;
            Ok(NnTensor::U8(out))
        }
    }
}

fn op_expand(data: &NnTensor, target_spec: &[i64]) -> Result<NnTensor, VoiceError> {
    let mut target_dims = Vec::with_capacity(target_spec.len());
    for &d in target_spec {
        if d < 0 {
            return Err(VoiceError::Inference(format!("Negative Expand dim {d}")));
        }
        target_dims.push(d as usize);
    }
    let out_shape = broadcast_shape(data.shape(), &target_dims)?;
    broadcast_tensor_to_shape(data, &out_shape)
}

pub fn broadcast_tensor_to_shape(
    data: &NnTensor,
    out_shape: &[usize],
) -> Result<NnTensor, VoiceError> {
    let out_len = checked_element_count(out_shape)?;
    let in_sh = data.shape();
    let in_strides = make_standard_strides(in_sh);
    let rank_diff = out_shape.len() - in_sh.len();
    let mut b_strides = vec![0usize; out_shape.len()];
    for i in 0..in_sh.len() {
        b_strides[rank_diff + i] = if in_sh[i] == 1 { 0 } else { in_strides[i] };
    }
    let out_strides = make_standard_strides(out_shape);

    fn map_copy<T: Copy + Default>(
        src: &[T],
        out_len: usize,
        out_shape: &[usize],
        out_strides: &[usize],
        b_strides: &[usize],
    ) -> Vec<T> {
        if out_len == 0 || src.is_empty() {
            return vec![T::default(); out_len];
        }
        let mut dst = vec![T::default(); out_len];
        for (lin, slot) in dst.iter_mut().enumerate() {
            let mut rem = lin;
            let mut src_idx = 0usize;
            for d in 0..out_shape.len() {
                let coord = rem / out_strides[d];
                rem %= out_strides[d];
                src_idx += coord * b_strides[d];
            }
            *slot = src[src_idx];
        }
        dst
    }

    match data {
        NnTensor::F32(a) => {
            let s = a
                .as_slice()
                .map(|v| v.to_vec())
                .unwrap_or_else(|| a.iter().copied().collect());
            let dst = map_copy(&s, out_len, out_shape, &out_strides, &b_strides);
            let arr = ArrayD::from_shape_vec(IxDyn(out_shape), dst)
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            Ok(NnTensor::F32(arr))
        }
        NnTensor::I64(a) => {
            let s = a
                .as_slice()
                .map(|v| v.to_vec())
                .unwrap_or_else(|| a.iter().copied().collect());
            let dst = map_copy(&s, out_len, out_shape, &out_strides, &b_strides);
            let arr = ArrayD::from_shape_vec(IxDyn(out_shape), dst)
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            Ok(NnTensor::I64(arr))
        }
        NnTensor::I32(a) => {
            let s = a
                .as_slice()
                .map(|v| v.to_vec())
                .unwrap_or_else(|| a.iter().copied().collect());
            let dst = map_copy(&s, out_len, out_shape, &out_strides, &b_strides);
            let arr = ArrayD::from_shape_vec(IxDyn(out_shape), dst)
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            Ok(NnTensor::I32(arr))
        }
        NnTensor::Bool(a) => {
            let s = a
                .as_slice()
                .map(|v| v.to_vec())
                .unwrap_or_else(|| a.iter().copied().collect());
            let dst = map_copy(&s, out_len, out_shape, &out_strides, &b_strides);
            let arr = ArrayD::from_shape_vec(IxDyn(out_shape), dst)
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            Ok(NnTensor::Bool(arr))
        }
        NnTensor::I8(a) => {
            let s = a
                .as_slice()
                .map(|v| v.to_vec())
                .unwrap_or_else(|| a.iter().copied().collect());
            let dst = map_copy(&s, out_len, out_shape, &out_strides, &b_strides);
            let arr = ArrayD::from_shape_vec(IxDyn(out_shape), dst)
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            Ok(NnTensor::I8(arr))
        }
        NnTensor::U8(a) => {
            let s = a
                .as_slice()
                .map(|v| v.to_vec())
                .unwrap_or_else(|| a.iter().copied().collect());
            let dst = map_copy(&s, out_len, out_shape, &out_strides, &b_strides);
            let arr = ArrayD::from_shape_vec(IxDyn(out_shape), dst)
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            Ok(NnTensor::U8(arr))
        }
    }
}

fn op_tile(data: &NnTensor, repeats: &[i64]) -> Result<NnTensor, VoiceError> {
    let in_sh = data.shape();
    if repeats.len() != in_sh.len() {
        return Err(VoiceError::Inference(
            "Tile repeats rank mismatch".to_owned(),
        ));
    }
    let out_shape: Vec<usize> = in_sh
        .iter()
        .zip(repeats)
        .map(|(&d, &r)| d.saturating_mul(r.max(0) as usize))
        .collect();
    let in_strides = make_standard_strides(in_sh);
    let out_strides = make_standard_strides(&out_shape);
    let out_len = checked_element_count(&out_shape)?;

    fn tile_copy<T: Copy + Default>(
        src: &[T],
        in_sh: &[usize],
        in_strides: &[usize],
        out_len: usize,
        out_strides: &[usize],
    ) -> Vec<T> {
        if out_len == 0 || src.is_empty() {
            return vec![T::default(); out_len];
        }
        let mut dst = vec![T::default(); out_len];
        for (lin, slot) in dst.iter_mut().enumerate() {
            let mut rem = lin;
            let mut src_idx = 0usize;
            for d in 0..in_sh.len() {
                let coord = rem / out_strides[d];
                rem %= out_strides[d];
                src_idx += (coord % in_sh[d]) * in_strides[d];
            }
            *slot = src[src_idx];
        }
        dst
    }

    match data {
        NnTensor::F32(a) => {
            let s: Vec<f32> = a.iter().copied().collect();
            let dst = tile_copy(&s, in_sh, &in_strides, out_len, &out_strides);
            Ok(NnTensor::F32(
                ArrayD::from_shape_vec(IxDyn(&out_shape), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::I64(a) => {
            let s: Vec<i64> = a.iter().copied().collect();
            let dst = tile_copy(&s, in_sh, &in_strides, out_len, &out_strides);
            Ok(NnTensor::I64(
                ArrayD::from_shape_vec(IxDyn(&out_shape), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::I32(a) => {
            let s: Vec<i32> = a.iter().copied().collect();
            let dst = tile_copy(&s, in_sh, &in_strides, out_len, &out_strides);
            Ok(NnTensor::I32(
                ArrayD::from_shape_vec(IxDyn(&out_shape), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::Bool(a) => {
            let s: Vec<bool> = a.iter().copied().collect();
            let dst = tile_copy(&s, in_sh, &in_strides, out_len, &out_strides);
            Ok(NnTensor::Bool(
                ArrayD::from_shape_vec(IxDyn(&out_shape), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::I8(a) => {
            let s: Vec<i8> = a.iter().copied().collect();
            let dst = tile_copy(&s, in_sh, &in_strides, out_len, &out_strides);
            Ok(NnTensor::I8(
                ArrayD::from_shape_vec(IxDyn(&out_shape), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::U8(a) => {
            let s: Vec<u8> = a.iter().copied().collect();
            let dst = tile_copy(&s, in_sh, &in_strides, out_len, &out_strides);
            Ok(NnTensor::U8(
                ArrayD::from_shape_vec(IxDyn(&out_shape), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
    }
}

fn op_gather(data: &NnTensor, indices: &NnTensor, axis_i64: i64) -> Result<NnTensor, VoiceError> {
    let in_sh = data.shape();
    let axis = normalize_axis(axis_i64, in_sh.len())?;
    let idx_sh = indices.shape();
    let idx_vals = indices.to_i64_vec();
    let axis_dim = in_sh[axis] as isize;

    let mut out_sh = Vec::with_capacity(in_sh.len() - 1 + idx_sh.len());
    out_sh.extend_from_slice(&in_sh[..axis]);
    out_sh.extend_from_slice(idx_sh);
    out_sh.extend_from_slice(&in_sh[axis + 1..]);

    let outer: usize = in_sh[..axis].iter().product();
    let inner: usize = in_sh[axis + 1..].iter().product();

    fn gather_copy<T: Copy + Default>(
        src: &[T],
        outer: usize,
        axis_dim_usize: usize,
        axis_dim: isize,
        inner: usize,
        idx_vals: &[i64],
    ) -> Result<Vec<T>, VoiceError> {
        let mut out = Vec::with_capacity(outer * idx_vals.len() * inner);
        for o in 0..outer {
            let o_off = o * axis_dim_usize * inner;
            for &raw_idx in idx_vals {
                let mut i = raw_idx as isize;
                if i < 0 {
                    i += axis_dim;
                }
                if i < 0 || i >= axis_dim {
                    return Err(VoiceError::Inference(format!(
                        "Gather index {raw_idx} out of bounds for dim {axis_dim}"
                    )));
                }
                let start = o_off + (i as usize) * inner;
                out.extend_from_slice(&src[start..start + inner]);
            }
        }
        Ok(out)
    }

    match data {
        NnTensor::F32(a) => {
            let s: Cow<'_, [f32]> = match a.as_slice() {
                Some(sl) => Cow::Borrowed(sl),
                None => Cow::Owned(a.iter().copied().collect()),
            };
            let dst = gather_copy(&s, outer, in_sh[axis], axis_dim, inner, &idx_vals)?;
            Ok(NnTensor::F32(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::I64(a) => {
            let s: Cow<'_, [i64]> = match a.as_slice() {
                Some(sl) => Cow::Borrowed(sl),
                None => Cow::Owned(a.iter().copied().collect()),
            };
            let dst = gather_copy(&s, outer, in_sh[axis], axis_dim, inner, &idx_vals)?;
            Ok(NnTensor::I64(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::I32(a) => {
            let s: Cow<'_, [i32]> = match a.as_slice() {
                Some(sl) => Cow::Borrowed(sl),
                None => Cow::Owned(a.iter().copied().collect()),
            };
            let dst = gather_copy(&s, outer, in_sh[axis], axis_dim, inner, &idx_vals)?;
            Ok(NnTensor::I32(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::Bool(a) => {
            let s: Cow<'_, [bool]> = match a.as_slice() {
                Some(sl) => Cow::Borrowed(sl),
                None => Cow::Owned(a.iter().copied().collect()),
            };
            let dst = gather_copy(&s, outer, in_sh[axis], axis_dim, inner, &idx_vals)?;
            Ok(NnTensor::Bool(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::I8(a) => {
            let s: Cow<'_, [i8]> = match a.as_slice() {
                Some(sl) => Cow::Borrowed(sl),
                None => Cow::Owned(a.iter().copied().collect()),
            };
            let dst = gather_copy(&s, outer, in_sh[axis], axis_dim, inner, &idx_vals)?;
            Ok(NnTensor::I8(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::U8(a) => {
            let s: Cow<'_, [u8]> = match a.as_slice() {
                Some(sl) => Cow::Borrowed(sl),
                None => Cow::Owned(a.iter().copied().collect()),
            };
            let dst = gather_copy(&s, outer, in_sh[axis], axis_dim, inner, &idx_vals)?;
            Ok(NnTensor::U8(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
    }
}

fn op_gather_elements(
    data: &NnTensor,
    indices: &NnTensor,
    axis_i64: i64,
) -> Result<NnTensor, VoiceError> {
    let in_sh = data.shape();
    let idx_sh = indices.shape();
    if in_sh.len() != idx_sh.len() {
        return Err(VoiceError::Inference(
            "GatherElements rank mismatch".to_owned(),
        ));
    }
    let axis = normalize_axis(axis_i64, in_sh.len())?;
    let idx_len = checked_element_count(idx_sh)?;
    let in_strides = make_standard_strides(in_sh);
    let idx_strides = make_standard_strides(idx_sh);
    let idx_vals = indices.to_i64_vec();
    let axis_dim = in_sh[axis] as isize;
    if idx_len > 0 && axis_dim == 0 {
        return Err(VoiceError::Inference(
            "GatherElements indexed zero-sized axis".to_owned(),
        ));
    }

    let src = data.to_f32_owned()?;
    let src_s: Vec<f32> = src.iter().copied().collect();
    let mut dst = Vec::with_capacity(idx_vals.len());
    for (lin, &raw_i) in idx_vals.iter().enumerate() {
        let mut rem = lin;
        let mut src_idx = 0usize;
        for d in 0..idx_sh.len() {
            let coord = rem / idx_strides[d];
            rem %= idx_strides[d];
            let actual = if d == axis {
                let mut i = raw_i as isize;
                if i < 0 {
                    i += axis_dim;
                }
                i.clamp(0, axis_dim - 1) as usize
            } else {
                coord
            };
            src_idx += actual * in_strides[d];
        }
        dst.push(src_s[src_idx]);
    }
    let arr = ArrayD::from_shape_vec(IxDyn(idx_sh), dst)
        .map_err(|e| VoiceError::Inference(e.to_string()))?;
    if matches!(data, NnTensor::I64(_)) {
        Ok(NnTensor::I64(arr.mapv(|v| v as i64)))
    } else if matches!(data, NnTensor::I32(_)) {
        Ok(NnTensor::I32(arr.mapv(|v| v as i32)))
    } else if matches!(data, NnTensor::Bool(_)) {
        Ok(NnTensor::Bool(arr.mapv(|v| v != 0.0)))
    } else if matches!(data, NnTensor::I8(_)) {
        Ok(NnTensor::I8(arr.mapv(|v| v as i8)))
    } else if matches!(data, NnTensor::U8(_)) {
        Ok(NnTensor::U8(arr.mapv(|v| v as u8)))
    } else {
        Ok(NnTensor::F32(arr))
    }
}

fn op_slice(
    data: &NnTensor,
    starts: &[i64],
    ends: &[i64],
    axes_opt: Option<&[i64]>,
    steps_opt: Option<&[i64]>,
) -> Result<NnTensor, VoiceError> {
    let in_sh = data.shape();
    let rank = in_sh.len();
    let mut r_starts = vec![0isize; rank];
    let mut r_ends: Vec<isize> = in_sh.iter().map(|&d| d as isize).collect();
    let mut r_steps = vec![1isize; rank];

    for (idx, (&s_raw, &e_raw)) in starts.iter().zip(ends.iter()).enumerate() {
        let ax_raw = axes_opt
            .and_then(|a| a.get(idx).copied())
            .unwrap_or(idx as i64);
        let ax = normalize_axis(ax_raw, rank)?;
        let step_raw = steps_opt.and_then(|st| st.get(idx).copied()).unwrap_or(1);
        if step_raw == 0 {
            return Err(VoiceError::Inference(
                "Slice step cannot be zero".to_owned(),
            ));
        }
        let step = step_raw as isize;
        let dim = in_sh[ax] as isize;

        let s_norm = if s_raw < 0 {
            dim + s_raw as isize
        } else {
            s_raw as isize
        };
        let e_norm = if e_raw < 0 {
            dim + e_raw as isize
        } else {
            e_raw as isize
        };

        if dim == 0 {
            r_starts[ax] = 0;
            r_ends[ax] = 0;
        } else if step > 0 {
            r_starts[ax] = s_norm.clamp(0, dim);
            r_ends[ax] = e_norm.clamp(0, dim);
        } else {
            r_starts[ax] = s_norm.clamp(-1, dim - 1);
            r_ends[ax] = e_norm.clamp(-1, dim - 1);
        }
        r_steps[ax] = step;
    }

    if r_steps.iter().all(|&s| s >= 1) {
        let slice_specs: Vec<Slice> = (0..rank)
            .map(|d| Slice::new(r_starts[d], Some(r_ends[d]), r_steps[d]))
            .collect();
        match data {
            NnTensor::F32(a) => {
                let view = a.slice_each_axis(|ax| slice_specs[ax.axis.index()]);
                return Ok(NnTensor::F32(view.as_standard_layout().into_owned()));
            }
            NnTensor::I64(a) => {
                let view = a.slice_each_axis(|ax| slice_specs[ax.axis.index()]);
                return Ok(NnTensor::I64(view.as_standard_layout().into_owned()));
            }
            NnTensor::I32(a) => {
                let view = a.slice_each_axis(|ax| slice_specs[ax.axis.index()]);
                return Ok(NnTensor::I32(view.as_standard_layout().into_owned()));
            }
            NnTensor::Bool(a) => {
                let view = a.slice_each_axis(|ax| slice_specs[ax.axis.index()]);
                return Ok(NnTensor::Bool(view.as_standard_layout().into_owned()));
            }
            NnTensor::I8(a) => {
                let view = a.slice_each_axis(|ax| slice_specs[ax.axis.index()]);
                return Ok(NnTensor::I8(view.as_standard_layout().into_owned()));
            }
            NnTensor::U8(a) => {
                let view = a.slice_each_axis(|ax| slice_specs[ax.axis.index()]);
                return Ok(NnTensor::U8(view.as_standard_layout().into_owned()));
            }
        }
    }

    let mut out_sh = Vec::with_capacity(rank);
    let mut axis_coords = Vec::with_capacity(rank);
    for d in 0..rank {
        let mut coords = Vec::new();
        let st = r_steps[d];
        let mut c = r_starts[d];
        if st > 0 {
            while c < r_ends[d] {
                coords.push(c as usize);
                c += st;
            }
        } else {
            while c > r_ends[d] {
                coords.push(c as usize);
                c += st;
            }
        }
        out_sh.push(coords.len());
        axis_coords.push(coords);
    }

    let in_strides = make_standard_strides(in_sh);
    let out_strides = make_standard_strides(&out_sh);
    let out_len = checked_element_count(&out_sh)?;

    fn copy_slice<T: Copy + Default>(
        src: &[T],
        out_len: usize,
        out_sh: &[usize],
        out_strides: &[usize],
        axis_coords: &[Vec<usize>],
        in_strides: &[usize],
    ) -> Vec<T> {
        if out_len == 0 || src.is_empty() {
            return vec![T::default(); out_len];
        }
        let mut dst = vec![T::default(); out_len];
        for (lin, slot) in dst.iter_mut().enumerate() {
            let mut rem = lin;
            let mut src_idx = 0usize;
            for d in 0..out_sh.len() {
                let c = rem / out_strides[d];
                rem %= out_strides[d];
                src_idx += axis_coords[d][c] * in_strides[d];
            }
            *slot = src[src_idx];
        }
        dst
    }

    match data {
        NnTensor::F32(a) => {
            let s: Vec<f32> = a.iter().copied().collect();
            let dst = copy_slice(
                &s,
                out_len,
                &out_sh,
                &out_strides,
                &axis_coords,
                &in_strides,
            );
            Ok(NnTensor::F32(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::I64(a) => {
            let s: Vec<i64> = a.iter().copied().collect();
            let dst = copy_slice(
                &s,
                out_len,
                &out_sh,
                &out_strides,
                &axis_coords,
                &in_strides,
            );
            Ok(NnTensor::I64(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::I32(a) => {
            let s: Vec<i32> = a.iter().copied().collect();
            let dst = copy_slice(
                &s,
                out_len,
                &out_sh,
                &out_strides,
                &axis_coords,
                &in_strides,
            );
            Ok(NnTensor::I32(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::Bool(a) => {
            let s: Vec<bool> = a.iter().copied().collect();
            let dst = copy_slice(
                &s,
                out_len,
                &out_sh,
                &out_strides,
                &axis_coords,
                &in_strides,
            );
            Ok(NnTensor::Bool(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::I8(a) => {
            let s: Vec<i8> = a.iter().copied().collect();
            let dst = copy_slice(
                &s,
                out_len,
                &out_sh,
                &out_strides,
                &axis_coords,
                &in_strides,
            );
            Ok(NnTensor::I8(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
        NnTensor::U8(a) => {
            let s: Vec<u8> = a.iter().copied().collect();
            let dst = copy_slice(
                &s,
                out_len,
                &out_sh,
                &out_strides,
                &axis_coords,
                &in_strides,
            );
            Ok(NnTensor::U8(
                ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
                    .map_err(|e| VoiceError::Inference(e.to_string()))?,
            ))
        }
    }
}

fn op_pad(
    data: &NnTensor,
    pads: &[i64],
    const_val: Option<&NnTensor>,
    mode: &str,
) -> Result<NnTensor, VoiceError> {
    let in_sh = data.shape();
    let rank = in_sh.len();
    if pads.len() != rank * 2 {
        return Err(VoiceError::Inference(format!(
            "Pad expected {} pad entries for rank {rank}",
            rank * 2
        )));
    }
    let out_sh: Vec<usize> = (0..rank)
        .map(|d| (in_sh[d] as isize + pads[d] as isize + pads[d + rank] as isize).max(0) as usize)
        .collect();
    let in_strides = make_standard_strides(in_sh);
    let out_strides = make_standard_strides(&out_sh);
    let out_len = checked_element_count(&out_sh)?;

    let fill = const_val
        .and_then(|c| c.to_f32_owned().ok())
        .and_then(|a| a.iter().copied().next())
        .unwrap_or(0.0);
    let src = data.to_f32_owned()?;
    let src_s: Vec<f32> = src.iter().copied().collect();
    let mut dst = vec![fill; out_len];

    for (lin, slot) in dst.iter_mut().enumerate() {
        let mut rem = lin;
        let mut src_idx = 0usize;
        let mut inside = true;
        for d in 0..rank {
            let coord = (rem / out_strides[d]) as isize;
            rem %= out_strides[d];
            let mut p = coord - pads[d] as isize;
            let len = in_sh[d] as isize;
            if p < 0 || p >= len {
                match mode {
                    "reflect" if len > 1 => {
                        while p < 0 || p >= len {
                            if p < 0 {
                                p = -p;
                            } else {
                                p = 2 * len - 2 - p;
                            }
                        }
                    }
                    "edge" if len > 0 => {
                        p = p.clamp(0, len - 1);
                    }
                    _ => {
                        inside = false;
                        break;
                    }
                }
            }
            src_idx += (p as usize) * in_strides[d];
        }
        if inside && !src_s.is_empty() {
            *slot = src_s[src_idx];
        }
    }

    let arr = ArrayD::from_shape_vec(IxDyn(&out_sh), dst)
        .map_err(|e| VoiceError::Inference(e.to_string()))?;
    match data {
        NnTensor::F32(_) => Ok(NnTensor::F32(arr)),
        NnTensor::I64(_) => Ok(NnTensor::I64(arr.mapv(|v| v as i64))),
        NnTensor::I32(_) => Ok(NnTensor::I32(arr.mapv(|v| v as i32))),
        NnTensor::Bool(_) => Ok(NnTensor::Bool(arr.mapv(|v| v != 0.0))),
        NnTensor::I8(_) => Ok(NnTensor::I8(arr.mapv(|v| v as i8))),
        NnTensor::U8(_) => Ok(NnTensor::U8(arr.mapv(|v| v as u8))),
    }
}
