use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use crate::error::VoiceError;

/// Safety cap for `.onnx` model artifacts (1 GiB) to block special files or OOM bombs.
const MAX_ONNX_FILE_BYTES: u64 = 1024 * 1024 * 1024;
/// Maximum nested ONNX subgraph depth (e.g., nested `If` branches).
const MAX_PROTO_SUBGRAPH_DEPTH: usize = 16;

/// ONNX `TensorProto.DataType` numeric tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnnxDtype {
    Float32,
    Uint8,
    Int8,
    Int32,
    Int64,
    Bool,
    Float64,
}

impl OnnxDtype {
    pub fn from_proto_i32(v: i64) -> Result<Self, VoiceError> {
        match v {
            1 => Ok(Self::Float32),
            2 => Ok(Self::Uint8),
            3 => Ok(Self::Int8),
            6 => Ok(Self::Int32),
            7 => Ok(Self::Int64),
            9 => Ok(Self::Bool),
            11 => Ok(Self::Float64),
            other => Err(VoiceError::Inference(format!(
                "Unsupported ONNX tensor dtype id {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone)]
pub struct OnnxTensorProto {
    pub name: String,
    pub dims: Vec<usize>,
    pub dtype: OnnxDtype,
    pub float_data: Vec<f32>,
    pub int64_data: Vec<i64>,
    pub int32_data: Vec<i32>,
    pub raw_data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct OnnxValueInfo {
    pub name: String,
    pub dtype: OnnxDtype,
    /// Negative values (`-1`) represent symbolic / dynamic axes.
    pub shape: Vec<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct OnnxAttribute {
    pub name: String,
    pub f: Option<f32>,
    pub i: Option<i64>,
    pub s: Option<String>,
    pub t: Option<OnnxTensorProto>,
    pub g: Option<OnnxGraphProto>,
    pub floats: Vec<f32>,
    pub ints: Vec<i64>,
}

#[derive(Debug, Clone)]
pub struct OnnxNode {
    pub op_type: String,
    pub name: String,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub attrs: HashMap<String, OnnxAttribute>,
}

#[derive(Debug, Clone, Default)]
pub struct OnnxGraphProto {
    pub name: String,
    pub nodes: Vec<OnnxNode>,
    pub initializers: Vec<OnnxTensorProto>,
    pub inputs: Vec<OnnxValueInfo>,
    pub outputs: Vec<OnnxValueInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct OnnxModelProto {
    pub opset_version: i64,
    pub metadata: HashMap<String, String>,
    pub graph: OnnxGraphProto,
}

impl OnnxModelProto {
    pub fn from_file(path: &Path) -> Result<Self, VoiceError> {
        let meta = fs::metadata(path).map_err(|e| {
            VoiceError::Inference(format!("Failed reading {}: {e}", path.display()))
        })?;
        if !meta.is_file() {
            return Err(VoiceError::Inference(format!(
                "ONNX path {} is not a regular file",
                path.display()
            )));
        }
        if meta.len() > MAX_ONNX_FILE_BYTES {
            return Err(VoiceError::Inference(format!(
                "ONNX file {} exceeds 1 GiB safety cap",
                path.display()
            )));
        }
        let file = File::open(path).map_err(|e| {
            VoiceError::Inference(format!("Failed reading {}: {e}", path.display()))
        })?;
        if !file
            .metadata()
            .map_err(|e| VoiceError::Inference(format!("Failed stat {}: {e}", path.display())))?
            .is_file()
        {
            return Err(VoiceError::Inference(format!(
                "ONNX descriptor {} is not a regular file",
                path.display()
            )));
        }
        let cap = (meta.len() as usize).min(16 * 1024 * 1024);
        let mut bytes = Vec::with_capacity(cap);
        file.take(MAX_ONNX_FILE_BYTES.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| {
                VoiceError::Inference(format!("Failed reading {}: {e}", path.display()))
            })?;
        if bytes.len() as u64 > MAX_ONNX_FILE_BYTES {
            return Err(VoiceError::Inference(format!(
                "ONNX file {} exceeded 1 GiB while reading",
                path.display()
            )));
        }
        parse_model_proto(&bytes)
    }
}

fn read_varint(buf: &[u8], pos: &mut usize) -> Result<u64, VoiceError> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        if *pos >= buf.len() {
            return Err(VoiceError::Inference(
                "Truncated protobuf varint".to_owned(),
            ));
        }
        let b = buf[*pos];
        *pos += 1;
        result |= u64::from(b & 0x7f) << shift;
        if (b & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 64 {
            return Err(VoiceError::Inference(
                "Overflowing protobuf varint".to_owned(),
            ));
        }
    }
}

enum WireValue<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed32([u8; 4]),
    Fixed64(()),
}

struct ProtoIter<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ProtoIter<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn next_field(&mut self) -> Result<Option<(u32, WireValue<'a>)>, VoiceError> {
        if self.pos >= self.buf.len() {
            return Ok(None);
        }
        let tag = read_varint(self.buf, &mut self.pos)?;
        let field_num = (tag >> 3) as u32;
        let wire_type = (tag & 0x07) as u8;
        let val = match wire_type {
            0 => WireValue::Varint(read_varint(self.buf, &mut self.pos)?),
            1 => {
                if self.pos + 8 > self.buf.len() {
                    return Err(VoiceError::Inference("Truncated fixed64".to_owned()));
                }
                self.pos += 8;
                WireValue::Fixed64(())
            }
            2 => {
                let len_u64 = read_varint(self.buf, &mut self.pos)?;
                let len = usize::try_from(len_u64).map_err(|_| {
                    VoiceError::Inference("Protobuf field length overflow".to_owned())
                })?;
                let end = self.pos.checked_add(len).ok_or_else(|| {
                    VoiceError::Inference("Length overflow in protobuf".to_owned())
                })?;
                if end > self.buf.len() {
                    return Err(VoiceError::Inference(
                        "Truncated length-delimited field".to_owned(),
                    ));
                }
                let slice = &self.buf[self.pos..end];
                self.pos = end;
                WireValue::Bytes(slice)
            }
            5 => {
                if self.pos + 4 > self.buf.len() {
                    return Err(VoiceError::Inference("Truncated fixed32".to_owned()));
                }
                let mut arr = [0u8; 4];
                arr.copy_from_slice(&self.buf[self.pos..self.pos + 4]);
                self.pos += 4;
                WireValue::Fixed32(arr)
            }
            other => {
                return Err(VoiceError::Inference(format!(
                    "Unsupported protobuf wire type {other}"
                )));
            }
        };
        Ok(Some((field_num, val)))
    }
}

fn read_packed_varints_i64(bytes: &[u8]) -> Result<Vec<i64>, VoiceError> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    while pos < bytes.len() {
        out.push(read_varint(bytes, &mut pos)? as i64);
    }
    Ok(out)
}

fn read_packed_f32(bytes: &[u8]) -> Result<Vec<f32>, VoiceError> {
    if !bytes.len().is_multiple_of(4) {
        return Err(VoiceError::Inference(
            "Invalid packed f32 byte length".to_owned(),
        ));
    }
    let mut out = Vec::with_capacity(bytes.len() / 4);
    for &[a, b, c, d] in bytes.as_chunks::<4>().0 {
        out.push(f32::from_le_bytes([a, b, c, d]));
    }
    Ok(out)
}

fn parse_model_proto(bytes: &[u8]) -> Result<OnnxModelProto, VoiceError> {
    let mut model = OnnxModelProto {
        opset_version: 13,
        ..Default::default()
    };
    let mut it = ProtoIter::new(bytes);
    while let Some((fn_id, val)) = it.next_field()? {
        match (fn_id, val) {
            (7, WireValue::Bytes(gb)) => model.graph = parse_graph_proto_depth(gb, 0)?,
            (8, WireValue::Bytes(ob)) => {
                let (dom, ver) = parse_opset_import(ob)?;
                if dom.is_empty() || dom == "ai.onnx" {
                    model.opset_version = ver;
                }
            }
            (14, WireValue::Bytes(mb)) => {
                if let Some((k, v)) = parse_string_pair(mb)? {
                    model.metadata.insert(k, v);
                }
            }
            _ => {}
        }
    }
    Ok(model)
}

fn parse_opset_import(bytes: &[u8]) -> Result<(String, i64), VoiceError> {
    let mut domain = String::new();
    let mut ver = 13i64;
    let mut it = ProtoIter::new(bytes);
    while let Some((fn_id, val)) = it.next_field()? {
        match (fn_id, val) {
            (1, WireValue::Bytes(b)) => domain = String::from_utf8_lossy(b).into_owned(),
            (2, WireValue::Varint(v)) => ver = v as i64,
            _ => {}
        }
    }
    Ok((domain, ver))
}

fn parse_string_pair(bytes: &[u8]) -> Result<Option<(String, String)>, VoiceError> {
    let mut k = String::new();
    let mut v = String::new();
    let mut it = ProtoIter::new(bytes);
    while let Some((fn_id, val)) = it.next_field()? {
        match (fn_id, val) {
            (1, WireValue::Bytes(b)) => k = String::from_utf8_lossy(b).into_owned(),
            (2, WireValue::Bytes(b)) => v = String::from_utf8_lossy(b).into_owned(),
            _ => {}
        }
    }
    if k.is_empty() {
        Ok(None)
    } else {
        Ok(Some((k, v)))
    }
}

pub fn parse_graph_proto(bytes: &[u8]) -> Result<OnnxGraphProto, VoiceError> {
    parse_graph_proto_depth(bytes, 0)
}

fn parse_graph_proto_depth(bytes: &[u8], depth: usize) -> Result<OnnxGraphProto, VoiceError> {
    if depth > MAX_PROTO_SUBGRAPH_DEPTH {
        return Err(VoiceError::Inference(
            "ONNX protobuf subgraph nesting limit exceeded".to_owned(),
        ));
    }
    let mut graph = OnnxGraphProto::default();
    let mut it = ProtoIter::new(bytes);
    while let Some((fn_id, val)) = it.next_field()? {
        match (fn_id, val) {
            (1, WireValue::Bytes(nb)) => graph.nodes.push(parse_node_proto_depth(nb, depth)?),
            (2, WireValue::Bytes(sb)) => graph.name = String::from_utf8_lossy(sb).into_owned(),
            (5, WireValue::Bytes(tb)) => graph.initializers.push(parse_tensor_proto(tb)?),
            (11, WireValue::Bytes(ib)) => {
                if let Some(info) = parse_value_info(ib)? {
                    graph.inputs.push(info);
                }
            }
            (12, WireValue::Bytes(ob)) => {
                if let Some(info) = parse_value_info(ob)? {
                    graph.outputs.push(info);
                }
            }
            _ => {}
        }
    }
    Ok(graph)
}

fn parse_node_proto_depth(bytes: &[u8], depth: usize) -> Result<OnnxNode, VoiceError> {
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    let mut name = String::new();
    let mut op_type = String::new();
    let mut attrs = HashMap::new();
    let mut it = ProtoIter::new(bytes);
    while let Some((fn_id, val)) = it.next_field()? {
        match (fn_id, val) {
            (1, WireValue::Bytes(b)) => inputs.push(String::from_utf8_lossy(b).into_owned()),
            (2, WireValue::Bytes(b)) => outputs.push(String::from_utf8_lossy(b).into_owned()),
            (3, WireValue::Bytes(b)) => name = String::from_utf8_lossy(b).into_owned(),
            (4, WireValue::Bytes(b)) => op_type = String::from_utf8_lossy(b).into_owned(),
            (5, WireValue::Bytes(ab)) => {
                let attr = parse_attribute_proto_depth(ab, depth)?;
                if !attr.name.is_empty() {
                    attrs.insert(attr.name.clone(), attr);
                }
            }
            _ => {}
        }
    }
    Ok(OnnxNode {
        op_type,
        name,
        inputs,
        outputs,
        attrs,
    })
}

fn parse_attribute_proto_depth(bytes: &[u8], depth: usize) -> Result<OnnxAttribute, VoiceError> {
    let mut attr = OnnxAttribute::default();
    let mut it = ProtoIter::new(bytes);
    while let Some((fn_id, val)) = it.next_field()? {
        match (fn_id, val) {
            (1, WireValue::Bytes(b)) => attr.name = String::from_utf8_lossy(b).into_owned(),
            (2, WireValue::Fixed32(arr)) => attr.f = Some(f32::from_le_bytes(arr)),
            (3, WireValue::Varint(v)) => attr.i = Some(v as i64),
            (4, WireValue::Bytes(b)) => attr.s = Some(String::from_utf8_lossy(b).into_owned()),
            (5, WireValue::Bytes(tb)) => attr.t = Some(parse_tensor_proto(tb)?),
            (6, WireValue::Bytes(gb)) => attr.g = Some(parse_graph_proto_depth(gb, depth + 1)?),
            (7, WireValue::Fixed32(arr)) => attr.floats.push(f32::from_le_bytes(arr)),
            (7, WireValue::Bytes(pb)) => attr.floats.extend(read_packed_f32(pb)?),
            (8, WireValue::Varint(v)) => attr.ints.push(v as i64),
            (8, WireValue::Bytes(pb)) => attr.ints.extend(read_packed_varints_i64(pb)?),
            _ => {}
        }
    }
    Ok(attr)
}

fn parse_tensor_proto(bytes: &[u8]) -> Result<OnnxTensorProto, VoiceError> {
    let mut name = String::new();
    let mut dims = Vec::new();
    let mut dtype = OnnxDtype::Float32;
    let mut float_data = Vec::new();
    let mut int32_data = Vec::new();
    let mut int64_data = Vec::new();
    let mut raw_data = Vec::new();

    let mut it = ProtoIter::new(bytes);
    while let Some((fn_id, val)) = it.next_field()? {
        match (fn_id, val) {
            (1, WireValue::Varint(v)) => {
                let d = usize::try_from(v)
                    .map_err(|_| VoiceError::Inference("Tensor dimension overflow".to_owned()))?;
                dims.push(d);
            }
            (1, WireValue::Bytes(pb)) => {
                for d in read_packed_varints_i64(pb)? {
                    if d < 0 {
                        return Err(VoiceError::Inference(format!("Negative tensor dim {d}")));
                    }
                    dims.push(d as usize);
                }
            }
            (2, WireValue::Varint(dt)) => dtype = OnnxDtype::from_proto_i32(dt as i64)?,
            (4, WireValue::Fixed32(arr)) => float_data.push(f32::from_le_bytes(arr)),
            (4, WireValue::Bytes(pb)) => float_data.extend(read_packed_f32(pb)?),
            (5, WireValue::Varint(v)) => int32_data.push(v as i32),
            (5, WireValue::Bytes(pb)) => {
                for d in read_packed_varints_i64(pb)? {
                    int32_data.push(d as i32);
                }
            }
            (8, WireValue::Bytes(b)) => name = String::from_utf8_lossy(b).into_owned(),
            (9, WireValue::Bytes(b)) => raw_data = b.to_vec(),
            (11, WireValue::Varint(v)) => int64_data.push(v as i64),
            (11, WireValue::Bytes(pb)) => int64_data.extend(read_packed_varints_i64(pb)?),
            _ => {}
        }
    }

    Ok(OnnxTensorProto {
        name,
        dims,
        dtype,
        float_data,
        int64_data,
        int32_data,
        raw_data,
    })
}

fn parse_value_info(bytes: &[u8]) -> Result<Option<OnnxValueInfo>, VoiceError> {
    let mut name = String::new();
    let mut dtype = OnnxDtype::Float32;
    let mut shape = Vec::new();
    let mut it = ProtoIter::new(bytes);
    while let Some((fn_id, val)) = it.next_field()? {
        match (fn_id, val) {
            (1, WireValue::Bytes(b)) => name = String::from_utf8_lossy(b).into_owned(),
            (2, WireValue::Bytes(tb)) => {
                let (dt, sh) = parse_type_proto(tb)?;
                dtype = dt;
                shape = sh;
            }
            _ => {}
        }
    }
    if name.is_empty() {
        Ok(None)
    } else {
        Ok(Some(OnnxValueInfo { name, dtype, shape }))
    }
}

fn parse_type_proto(bytes: &[u8]) -> Result<(OnnxDtype, Vec<i64>), VoiceError> {
    let mut dtype = OnnxDtype::Float32;
    let mut shape = Vec::new();
    let mut it = ProtoIter::new(bytes);
    while let Some((fn_id, val)) = it.next_field()? {
        if fn_id == 1
            && let WireValue::Bytes(tt_bytes) = val
        {
            let mut tt = ProtoIter::new(tt_bytes);
            while let Some((tfn, tval)) = tt.next_field()? {
                match (tfn, tval) {
                    (1, WireValue::Varint(v)) => {
                        dtype = OnnxDtype::from_proto_i32(v as i64)?;
                    }
                    (2, WireValue::Bytes(sb)) => {
                        shape = parse_tensor_shape_proto(sb)?;
                    }
                    _ => {}
                }
            }
        }
    }
    Ok((dtype, shape))
}

fn parse_tensor_shape_proto(bytes: &[u8]) -> Result<Vec<i64>, VoiceError> {
    let mut dims = Vec::new();
    let mut it = ProtoIter::new(bytes);
    while let Some((fn_id, val)) = it.next_field()? {
        if fn_id == 1
            && let WireValue::Bytes(db) = val
        {
            let mut dim_val: Option<i64> = None;
            let mut dit = ProtoIter::new(db);
            while let Some((dfn, dval)) = dit.next_field()? {
                if dfn == 1
                    && let WireValue::Varint(v) = dval
                {
                    dim_val = Some(v as i64);
                }
            }
            dims.push(dim_val.unwrap_or(-1));
        }
    }
    Ok(dims)
}
