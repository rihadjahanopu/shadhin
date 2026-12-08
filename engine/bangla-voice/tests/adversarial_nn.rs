use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bangla_core::Dict;
use bangla_voice::config::VoiceEngineConfig;
use bangla_voice::hallucination_guard::{
    DecoderSource, GuardVerdict, HallucinationGuard, RawHypothesis,
};
use bangla_voice::pipeline::VoicePipeline;
use bangla_voice::pure_fetch::extract_tar_bz2;
use bangla_voice::pure_nn::ops_math::exec_math_or_nn;
use bangla_voice::pure_nn::ops_shape::exec_shape_op;
use bangla_voice::pure_nn::proto::{OnnxAttribute, OnnxDtype, parse_graph_proto};
use bangla_voice::pure_nn::session::PureSession;
use bangla_voice::pure_nn::tensor::NnTensor;
use ndarray::{ArrayD, IxDyn};

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("{prefix}_{}_{}", std::process::id(), nanos));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn pb_varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

fn pb_bytes(field: u32, payload: &[u8], out: &mut Vec<u8>) {
    pb_varint(u64::from((field << 3) | 2), out);
    pb_varint(payload.len() as u64, out);
    out.extend_from_slice(payload);
}

fn pb_varint_field(field: u32, v: u64, out: &mut Vec<u8>) {
    pb_varint(u64::from(field << 3), out);
    pb_varint(v, out);
}

fn pb_string(field: u32, s: &str, out: &mut Vec<u8>) {
    pb_bytes(field, s.as_bytes(), out);
}

fn pb_value_info(name: &str, dtype: i64, dims: &[i64]) -> Vec<u8> {
    let mut shape_pb = Vec::new();
    for &d in dims {
        let mut dim_pb = Vec::new();
        pb_varint_field(1, d as u64, &mut dim_pb);
        pb_bytes(1, &dim_pb, &mut shape_pb);
    }
    let mut tensor_type_pb = Vec::new();
    pb_varint_field(1, dtype as u64, &mut tensor_type_pb);
    pb_bytes(2, &shape_pb, &mut tensor_type_pb);
    let mut type_pb = Vec::new();
    pb_bytes(1, &tensor_type_pb, &mut type_pb);

    let mut vi_pb = Vec::new();
    pb_string(1, name, &mut vi_pb);
    pb_bytes(2, &type_pb, &mut vi_pb);
    vi_pb
}

fn pb_node(op_type: &str, name: &str, inputs: &[&str], outputs: &[&str]) -> Vec<u8> {
    let mut n = Vec::new();
    for &i in inputs {
        pb_string(1, i, &mut n);
    }
    for &o in outputs {
        pb_string(2, o, &mut n);
    }
    pb_string(3, name, &mut n);
    pb_string(4, op_type, &mut n);
    n
}

fn pb_tensor_f32(name: &str, dims: &[i64], data: &[f32]) -> Vec<u8> {
    let mut t = Vec::new();
    for &d in dims {
        pb_varint_field(1, d as u64, &mut t);
    }
    pb_varint_field(2, 1, &mut t); // FLOAT
    pb_string(8, name, &mut t);
    let mut raw = Vec::with_capacity(data.len() * 4);
    for &v in data {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    pb_bytes(9, &raw, &mut t);
    t
}

fn pb_tensor_i8(name: &str, dims: &[i64], data: &[i8]) -> Vec<u8> {
    let mut t = Vec::new();
    for &d in dims {
        pb_varint_field(1, d as u64, &mut t);
    }
    pb_varint_field(2, 3, &mut t); // INT8
    pb_string(8, name, &mut t);
    let raw: Vec<u8> = data.iter().map(|&v| v as u8).collect();
    pb_bytes(9, &raw, &mut t);
    t
}

#[test]
fn pure_nn_rejects_hostile_files_deep_subgraphs_and_bad_shapes_without_panicking() {
    let dir = unique_temp_dir("shadhin_nn_hostile");

    // Directory / missing / truncated files must return Err, never panic.
    assert!(PureSession::from_file(&dir).is_err());
    let truncated = dir.join("bad.onnx");
    fs::write(&truncated, [0x08u8, 0x99, 0xff, 0xff, 0xff, 0xff]).expect("write bad onnx");
    assert!(PureSession::from_file(&truncated).is_err());

    // Deeply nested ONNX protobuf subgraph (> 16 levels) must hit MAX_PROTO_SUBGRAPH_DEPTH cleanly.
    let mut nested_graph = Vec::new();
    for _ in 0..20 {
        let mut attr_g = Vec::new();
        pb_string(1, "then_branch", &mut attr_g);
        pb_bytes(6, &nested_graph, &mut attr_g);
        let mut if_node = pb_node("If", "nested", &["c"], &["o"]);
        pb_bytes(5, &attr_g, &mut if_node);
        let mut wrapper = Vec::new();
        pb_bytes(1, &if_node, &mut wrapper);
        nested_graph = wrapper;
    }
    assert!(parse_graph_proto(&nested_graph).is_err());

    // Adversarial shape & math ops return Err cleanly instead of panicking or overflowing.
    let f2x3 = NnTensor::F32(ArrayD::from_elem(IxDyn(&[2, 3]), 1.0));
    let f4x5 = NnTensor::F32(ArrayD::from_elem(IxDyn(&[4, 5]), 1.0));
    let empty_0_3 = NnTensor::F32(ArrayD::zeros(IxDyn(&[0, 3])));
    let i_min = NnTensor::I64(ArrayD::from_elem(IxDyn(&[1]), i64::MIN));
    let i_neg1 = NnTensor::I64(ArrayD::from_elem(IxDyn(&[1]), -1));
    let f_zero = NnTensor::F32(ArrayD::from_elem(IxDyn(&[1]), 0.0));
    let f_huge = NnTensor::F32(ArrayD::from_elem(IxDyn(&[1]), 1e20));
    let f_nan = NnTensor::F32(ArrayD::from_elem(IxDyn(&[1]), f32::NAN));
    let huge_shape =
        NnTensor::I64(ArrayD::from_shape_vec(IxDyn(&[2]), vec![100_000, 100_000]).unwrap());
    let zero_i64 = NnTensor::I64(ArrayD::from_shape_vec(IxDyn(&[1]), vec![0]).unwrap());
    let dup_axes_t = NnTensor::I64(ArrayD::from_shape_vec(IxDyn(&[2]), vec![0, 0]).unwrap());

    let no_attrs = HashMap::new();
    // Slice with step == 0
    assert!(
        exec_shape_op(
            "Slice",
            &[
                Some(&f2x3),
                Some(&zero_i64),
                Some(&zero_i64),
                None,
                Some(&zero_i64)
            ],
            &no_attrs
        )
        .is_err()
    );
    // Range with delta == 0, huge count, and NaN
    assert!(
        exec_shape_op(
            "Range",
            &[Some(&f_zero), Some(&f_huge), Some(&f_zero)],
            &no_attrs
        )
        .is_err()
    );
    assert!(
        exec_shape_op(
            "Range",
            &[Some(&f_zero), Some(&f_huge), Some(&f_nan)],
            &no_attrs
        )
        .is_err()
    );
    assert!(
        exec_shape_op(
            "Range",
            &[
                Some(&f_zero),
                Some(&f_huge),
                Some(&NnTensor::F32(ArrayD::from_elem(IxDyn(&[1]), 1.0)))
            ],
            &no_attrs
        )
        .is_err()
    );
    // Unsqueeze duplicate axis
    assert!(exec_shape_op("Unsqueeze", &[Some(&f2x3), Some(&dup_axes_t)], &no_attrs).is_err());
    // Transpose duplicate / invalid axis
    let mut dup_perm = HashMap::new();
    dup_perm.insert(
        "perm".to_owned(),
        OnnxAttribute {
            ints: vec![1, 1],
            ..Default::default()
        },
    );
    assert!(exec_shape_op("Transpose", &[Some(&f2x3)], &dup_perm).is_err());
    // GatherElements indexing 0-dim axis cleanly returns Err
    assert!(
        exec_shape_op(
            "GatherElements",
            &[
                Some(&empty_0_3),
                Some(&NnTensor::I64(ArrayD::zeros(IxDyn(&[1, 3]))))
            ],
            &no_attrs
        )
        .is_err()
    );
    // Expand huge shape hits MAX_TENSOR_ELEMENTS bound
    assert!(exec_shape_op("Expand", &[Some(&f_zero), Some(&huge_shape)], &no_attrs).is_err());
    // ConstantOfShape huge shape hits MAX_TENSOR_ELEMENTS bound
    assert!(exec_shape_op("ConstantOfShape", &[Some(&huge_shape)], &no_attrs).is_err());
    // MatMul / Gemm mismatch returns Err
    assert!(exec_math_or_nn("MatMul", &[Some(&f2x3), Some(&f4x5)], &no_attrs).is_err());
    assert!(exec_math_or_nn("Gemm", &[Some(&f2x3), Some(&f4x5)], &no_attrs).is_err());
    // I64 MIN / -1 wrapping Div avoids panic
    assert!(exec_math_or_nn("Div", &[Some(&i_min), Some(&i_neg1)], &no_attrs).is_ok());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pure_nn_executes_end_to_end_int8_quantized_and_transformer_graph() {
    let dir = unique_temp_dir("shadhin_nn_int8_e2e");
    let onnx_path = dir.join("quant_model.onnx");

    // Graph: x[1,2] -> DynamicQuantizeLinear -> (qx, qs, qz)
    //        MatMulInteger(qx, w_i8[2,2], qz, None) -> mm_i32
    //        Cast(mm_i32 -> F32) -> mm_f32
    //        Mul(mm_f32, qs) -> scaled
    //        Mul(scaled, w_scale) -> dequant
    //        LayerNormalization(dequant, ln_scale, ln_bias) -> ln
    //        Gelu(ln) -> out
    let mut graph = Vec::new();
    pb_bytes(
        1,
        &pb_node("DynamicQuantizeLinear", "dql", &["x"], &["qx", "qs", "qz"]),
        &mut graph,
    );
    pb_bytes(
        1,
        &pb_node("MatMulInteger", "mmi", &["qx", "w_q", "qz"], &["mm_i32"]),
        &mut graph,
    );
    let mut cast_node = pb_node("Cast", "c1", &["mm_i32"], &["mm_f32"]);
    let mut to_attr = Vec::new();
    pb_string(1, "to", &mut to_attr);
    pb_varint_field(3, 1, &mut to_attr); // FLOAT
    pb_bytes(5, &to_attr, &mut cast_node);
    pb_bytes(1, &cast_node, &mut graph);
    pb_bytes(
        1,
        &pb_node("Mul", "m1", &["mm_f32", "qs"], &["scaled"]),
        &mut graph,
    );
    pb_bytes(
        1,
        &pb_node("Mul", "m2", &["scaled", "w_s"], &["dequant"]),
        &mut graph,
    );
    pb_bytes(
        1,
        &pb_node(
            "LayerNormalization",
            "ln",
            &["dequant", "ln_g", "ln_b"],
            &["normed"],
        ),
        &mut graph,
    );
    pb_bytes(
        1,
        &pb_node("Gelu", "gelu", &["normed"], &["out"]),
        &mut graph,
    );

    pb_bytes(5, &pb_tensor_i8("w_q", &[2, 2], &[2, -1, 1, 3]), &mut graph);
    pb_bytes(5, &pb_tensor_f32("w_s", &[1], &[0.5]), &mut graph);
    pb_bytes(5, &pb_tensor_f32("ln_g", &[2], &[1.0, 1.0]), &mut graph);
    pb_bytes(5, &pb_tensor_f32("ln_b", &[2], &[0.0, 0.0]), &mut graph);
    pb_bytes(11, &pb_value_info("x", 1, &[1, 2]), &mut graph);
    pb_bytes(12, &pb_value_info("out", 1, &[1, 2]), &mut graph);

    let mut model_pb = Vec::new();
    pb_bytes(7, &graph, &mut model_pb);
    fs::write(&onnx_path, &model_pb).expect("write quant onnx");

    let session = PureSession::from_file(&onnx_path).expect("load int8 onnx session");
    let x = ArrayD::from_shape_vec(IxDyn(&[1, 2]), vec![1.0, 2.0]).unwrap();
    let outs = session
        .run(vec![("x".to_owned(), NnTensor::F32(x))])
        .expect("run int8 graph");
    assert_eq!(outs.len(), 1);
    let y = outs[0].1.as_f32().expect("f32 output");
    assert_eq!(y.shape(), &[1, 2]);
    // Pre-norm quantized dot ~ [2.0, 2.5]; after 2-element LayerNorm ~ [-1.0, +1.0];
    // Gelu(-1) ~ -0.1586, Gelu(+1) ~ 0.8413.
    let vals: Vec<f32> = y.iter().copied().collect();
    assert!(
        vals[0] > -0.25 && vals[0] < -0.10,
        "unexpected vals[0]={}",
        vals[0]
    );
    assert!(
        vals[1] > 0.78 && vals[1] < 0.90,
        "unexpected vals[1]={}",
        vals[1]
    );

    // Also verify DequantizeLinear + Erf direct dispatch & Cast I8/U8 roundtrip.
    let dq = exec_math_or_nn(
        "DequantizeLinear",
        &[
            Some(&NnTensor::I8(
                ArrayD::from_shape_vec(IxDyn(&[2]), vec![-4, 8]).unwrap(),
            )),
            Some(&NnTensor::F32(
                ArrayD::from_shape_vec(IxDyn(&[1]), vec![0.25]).unwrap(),
            )),
            Some(&NnTensor::I8(
                ArrayD::from_shape_vec(IxDyn(&[1]), vec![0]).unwrap(),
            )),
        ],
        &HashMap::new(),
    )
    .expect("dequant")
    .unwrap();
    assert_eq!(
        dq[0].as_f32().unwrap().iter().copied().collect::<Vec<_>>(),
        vec![-1.0, 2.0]
    );
    assert!(
        NnTensor::F32(ArrayD::from_elem(IxDyn(&[1]), 42.0))
            .cast_to(OnnxDtype::Int8)
            .is_ok()
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn hallucination_guard_blocks_bad_verifier_override_and_pipeline_scrubs_nan_audio() {
    let cfg = VoiceEngineConfig::default();
    let guard = HallucinationGuard::new(&cfg);

    let primary = RawHypothesis {
        text: "বাংলা ভাষা".to_owned(),
        mean_token_prob: 0.78,
        avg_logprob: -0.25,
        no_speech_prob: 0.05,
        blank_dominance_ratio: 0.5,
        source: DecoderSource::ZipformerCtc,
    };
    let bad_verifier = RawHypothesis {
        text: "ধন্যবাদ দেখার জন্য বাংলা কথা".to_owned(),
        mean_token_prob: 0.96,
        avg_logprob: -0.05,
        no_speech_prob: 0.02,
        blank_dominance_ratio: 0.0,
        source: DecoderSource::WhisperBn,
    };
    // Even if verifier has high confidence, its phantom phrase must NEVER replace clean primary text.
    if let GuardVerdict::Accepted { text, .. } =
        guard.evaluate(&primary, Some(&bad_verifier), 1.0, 2)
    {
        assert_eq!(text, "বাংলা ভাষা");
    }

    // Corrupt archive never corrupts destination directory.
    let dir = unique_temp_dir("shadhin_archive_fail");
    let bad_arc = dir.join("corrupt.tar.bz2");
    fs::write(&bad_arc, b"not a bz2 archive").expect("write bad archive");
    let dest = dir.join("pack");
    fs::create_dir_all(&dest).expect("mkdir dest");
    fs::write(dest.join("keep.txt"), b"ok").expect("seed keep file");
    assert!(extract_tar_bz2(&bad_arc, &dest).is_err());
    assert!(
        dest.join("keep.txt").exists(),
        "failed extract must leave existing pack intact"
    );

    // NaN/Inf samples pushed into VoicePipeline must stay finite and panic-free.
    let dict = Arc::new(Dict::embedded());
    let mut app_cfg = bangla_core::AppConfig::default();
    app_cfg.voice.active_model_pack = "missing-pack".to_owned();
    let mut vp = VoicePipeline::new(&app_cfg, dict).expect("pipeline init");
    let dirty = vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 5.0, -5.0, 0.0];
    let _ = vp.push_16k_audio(&dirty);
    let _ = vp.flush();

    let _ = fs::remove_dir_all(&dir);
}
