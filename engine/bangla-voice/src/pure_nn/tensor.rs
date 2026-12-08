use ndarray::{ArrayD, IxDyn};

use crate::error::VoiceError;
use crate::pure_nn::proto::{OnnxDtype, OnnxTensorProto};

/// Hard safety limit on single-tensor element count (64M elements = 256 MiB for FP32).
pub const MAX_TENSOR_ELEMENTS: usize = 64 * 1024 * 1024;

/// Computes `shape` element count with overflow checking and OOM safety bounds.
pub fn checked_element_count(shape: &[usize]) -> Result<usize, VoiceError> {
    let mut prod = 1usize;
    for &dim in shape {
        prod = prod.checked_mul(dim).ok_or_else(|| {
            VoiceError::Inference(format!("Tensor shape element count overflow: {shape:?}"))
        })?;
        if prod > MAX_TENSOR_ELEMENTS {
            return Err(VoiceError::Inference(format!(
                "Tensor element count {prod} exceeds MAX_TENSOR_ELEMENTS ({MAX_TENSOR_ELEMENTS})"
            )));
        }
    }
    Ok(prod)
}

/// Typed multidimensional tensor supporting FP32, Int64, Int32, Bool, Int8, and Uint8 ONNX storage.
#[derive(Debug, Clone, PartialEq)]
pub enum NnTensor {
    F32(ArrayD<f32>),
    I64(ArrayD<i64>),
    I32(ArrayD<i32>),
    Bool(ArrayD<bool>),
    I8(ArrayD<i8>),
    U8(ArrayD<u8>),
}

impl NnTensor {
    pub fn from_proto(p: &OnnxTensorProto) -> Result<Self, VoiceError> {
        let elems = checked_element_count(&p.dims)?;
        let shape = IxDyn(&p.dims);
        match p.dtype {
            OnnxDtype::Float32 => {
                let data = if !p.raw_data.is_empty() {
                    if !p.raw_data.len().is_multiple_of(4) {
                        return Err(VoiceError::Inference(
                            "Invalid f32 raw_data size".to_owned(),
                        ));
                    }
                    p.raw_data
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|&b| f32::from_le_bytes(b))
                        .collect()
                } else if !p.float_data.is_empty() {
                    p.float_data.clone()
                } else {
                    vec![0.0; elems]
                };
                let arr = ArrayD::from_shape_vec(shape, data).map_err(|e| {
                    VoiceError::Inference(format!("f32 shape mismatch ({}): {e}", p.name))
                })?;
                Ok(Self::F32(arr))
            }
            OnnxDtype::Int64 => {
                let data = if !p.raw_data.is_empty() {
                    if !p.raw_data.len().is_multiple_of(8) {
                        return Err(VoiceError::Inference(
                            "Invalid i64 raw_data size".to_owned(),
                        ));
                    }
                    p.raw_data
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .map(|&b| i64::from_le_bytes(b))
                        .collect()
                } else if !p.int64_data.is_empty() {
                    p.int64_data.clone()
                } else {
                    vec![0; elems]
                };
                let arr = ArrayD::from_shape_vec(shape, data).map_err(|e| {
                    VoiceError::Inference(format!("i64 shape mismatch ({}): {e}", p.name))
                })?;
                Ok(Self::I64(arr))
            }
            OnnxDtype::Int32 => {
                let data = if !p.raw_data.is_empty() {
                    if !p.raw_data.len().is_multiple_of(4) {
                        return Err(VoiceError::Inference(
                            "Invalid i32 raw_data size".to_owned(),
                        ));
                    }
                    p.raw_data
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|&b| i32::from_le_bytes(b))
                        .collect()
                } else if !p.int32_data.is_empty() {
                    p.int32_data.clone()
                } else {
                    vec![0; elems]
                };
                let arr = ArrayD::from_shape_vec(shape, data).map_err(|e| {
                    VoiceError::Inference(format!("i32 shape mismatch ({}): {e}", p.name))
                })?;
                Ok(Self::I32(arr))
            }
            OnnxDtype::Bool => {
                let data = if !p.raw_data.is_empty() {
                    p.raw_data.iter().map(|&b| b != 0).collect()
                } else if !p.int32_data.is_empty() {
                    p.int32_data.iter().map(|&b| b != 0).collect()
                } else {
                    vec![false; elems]
                };
                let arr = ArrayD::from_shape_vec(shape, data).map_err(|e| {
                    VoiceError::Inference(format!("bool shape mismatch ({}): {e}", p.name))
                })?;
                Ok(Self::Bool(arr))
            }
            OnnxDtype::Int8 => {
                let data = if !p.raw_data.is_empty() {
                    p.raw_data.iter().map(|&b| b as i8).collect()
                } else if !p.int32_data.is_empty() {
                    p.int32_data.iter().map(|&b| b as i8).collect()
                } else {
                    vec![0i8; elems]
                };
                let arr = ArrayD::from_shape_vec(shape, data).map_err(|e| {
                    VoiceError::Inference(format!("i8 shape mismatch ({}): {e}", p.name))
                })?;
                Ok(Self::I8(arr))
            }
            OnnxDtype::Uint8 => {
                let data = if !p.raw_data.is_empty() {
                    p.raw_data.clone()
                } else if !p.int32_data.is_empty() {
                    p.int32_data.iter().map(|&b| b as u8).collect()
                } else {
                    vec![0u8; elems]
                };
                let arr = ArrayD::from_shape_vec(shape, data).map_err(|e| {
                    VoiceError::Inference(format!("u8 shape mismatch ({}): {e}", p.name))
                })?;
                Ok(Self::U8(arr))
            }
            other => Err(VoiceError::Inference(format!(
                "Unsupported initializer dtype {other:?} in {}",
                p.name
            ))),
        }
    }

    pub fn shape(&self) -> &[usize] {
        match self {
            Self::F32(a) => a.shape(),
            Self::I64(a) => a.shape(),
            Self::I32(a) => a.shape(),
            Self::Bool(a) => a.shape(),
            Self::I8(a) => a.shape(),
            Self::U8(a) => a.shape(),
        }
    }

    pub fn rank(&self) -> usize {
        self.shape().len()
    }

    pub fn len(&self) -> usize {
        match self {
            Self::F32(a) => a.len(),
            Self::I64(a) => a.len(),
            Self::I32(a) => a.len(),
            Self::Bool(a) => a.len(),
            Self::I8(a) => a.len(),
            Self::U8(a) => a.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn as_f32(&self) -> Result<&ArrayD<f32>, VoiceError> {
        match self {
            Self::F32(a) => Ok(a),
            _ => Err(VoiceError::Inference(format!(
                "Expected Float32 tensor, got {:?}",
                self.shape()
            ))),
        }
    }

    pub fn to_f32_owned(&self) -> Result<ArrayD<f32>, VoiceError> {
        match self {
            Self::F32(a) => Ok(a.clone()),
            Self::I64(a) => Ok(a.mapv(|v| v as f32)),
            Self::I32(a) => Ok(a.mapv(|v| v as f32)),
            Self::Bool(a) => Ok(a.mapv(|v| if v { 1.0 } else { 0.0 })),
            Self::I8(a) => Ok(a.mapv(f32::from)),
            Self::U8(a) => Ok(a.mapv(f32::from)),
        }
    }

    pub fn to_i64_owned(&self) -> ArrayD<i64> {
        match self {
            Self::F32(a) => a.mapv(|v| v as i64),
            Self::I64(a) => a.clone(),
            Self::I32(a) => a.mapv(i64::from),
            Self::Bool(a) => a.mapv(i64::from),
            Self::I8(a) => a.mapv(i64::from),
            Self::U8(a) => a.mapv(i64::from),
        }
    }

    pub fn to_i32_owned(&self) -> ArrayD<i32> {
        match self {
            Self::F32(a) => a.mapv(|v| v as i32),
            Self::I64(a) => a.mapv(|v| v as i32),
            Self::I32(a) => a.clone(),
            Self::Bool(a) => a.mapv(i32::from),
            Self::I8(a) => a.mapv(i32::from),
            Self::U8(a) => a.mapv(i32::from),
        }
    }

    pub fn to_bool_owned(&self) -> ArrayD<bool> {
        match self {
            Self::F32(a) => a.mapv(|v| v != 0.0),
            Self::I64(a) => a.mapv(|v| v != 0),
            Self::I32(a) => a.mapv(|v| v != 0),
            Self::Bool(a) => a.clone(),
            Self::I8(a) => a.mapv(|v| v != 0),
            Self::U8(a) => a.mapv(|v| v != 0),
        }
    }

    pub fn to_i64_vec(&self) -> Vec<i64> {
        match self {
            Self::I64(a) => a.iter().copied().collect(),
            Self::I32(a) => a.iter().copied().map(i64::from).collect(),
            Self::F32(a) => a.iter().copied().map(|v| v as i64).collect(),
            Self::Bool(a) => a.iter().copied().map(i64::from).collect(),
            Self::I8(a) => a.iter().copied().map(i64::from).collect(),
            Self::U8(a) => a.iter().copied().map(i64::from).collect(),
        }
    }

    pub fn to_i32_vec(&self) -> Vec<i32> {
        match self {
            Self::I32(a) => a.iter().copied().collect(),
            Self::I64(a) => a.iter().copied().map(|v| v as i32).collect(),
            Self::F32(a) => a.iter().copied().map(|v| v as i32).collect(),
            Self::Bool(a) => a.iter().copied().map(i32::from).collect(),
            Self::I8(a) => a.iter().copied().map(i32::from).collect(),
            Self::U8(a) => a.iter().copied().map(i32::from).collect(),
        }
    }

    pub fn cast_to(&self, dtype: OnnxDtype) -> Result<Self, VoiceError> {
        match dtype {
            OnnxDtype::Float32 => Ok(Self::F32(self.to_f32_owned()?)),
            OnnxDtype::Int64 => Ok(Self::I64(self.to_i64_owned())),
            OnnxDtype::Int32 => Ok(Self::I32(self.to_i32_owned())),
            OnnxDtype::Bool => Ok(Self::Bool(self.to_bool_owned())),
            OnnxDtype::Int8 => Ok(Self::I8(self.to_i32_owned().mapv(|v| v as i8))),
            OnnxDtype::Uint8 => Ok(Self::U8(self.to_i32_owned().mapv(|v| v as u8))),
            other => Err(VoiceError::Inference(format!(
                "Unsupported Cast target dtype {other:?}"
            ))),
        }
    }
}

/// Normalizes an ONNX negative axis into `0..rank`.
pub fn normalize_axis(axis: i64, rank: usize) -> Result<usize, VoiceError> {
    let r = rank as isize;
    let a = if axis < 0 {
        r + axis as isize
    } else {
        axis as isize
    };
    if a < 0 || a >= r {
        return Err(VoiceError::Inference(format!(
            "Axis {axis} out of bounds for rank {rank}"
        )));
    }
    Ok(a as usize)
}

/// Computes NumPy-style broadcast output shape for two shapes `a` and `b`.
pub fn broadcast_shape(a: &[usize], b: &[usize]) -> Result<Vec<usize>, VoiceError> {
    let out_len = a.len().max(b.len());
    let mut out = vec![1usize; out_len];
    for i in 0..out_len {
        let da = if i < a.len() { a[a.len() - 1 - i] } else { 1 };
        let db = if i < b.len() { b[b.len() - 1 - i] } else { 1 };
        if da == db {
            out[out_len - 1 - i] = da;
        } else if da == 1 {
            out[out_len - 1 - i] = db;
        } else if db == 1 {
            out[out_len - 1 - i] = da;
        } else {
            return Err(VoiceError::Inference(format!(
                "Incompatible broadcast shapes {a:?} and {b:?}"
            )));
        }
    }
    let _ = checked_element_count(&out)?;
    Ok(out)
}

pub fn make_standard_strides(shape: &[usize]) -> Vec<usize> {
    let mut strides = vec![0usize; shape.len()];
    let mut acc = 1usize;
    for i in (0..shape.len()).rev() {
        strides[i] = acc;
        acc = acc.saturating_mul(shape[i].max(1));
    }
    strides
}
