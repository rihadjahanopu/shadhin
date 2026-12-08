use std::collections::HashMap;
use std::f32::consts::PI;
use std::hint::black_box;

use bangla_voice::audio::HighPassBiquad;
use bangla_voice::features::KaldiFbank;
use bangla_voice::pure_nn::ops_math::exec_math_or_nn;
use bangla_voice::pure_nn::tensor::NnTensor;
use criterion::{Criterion, criterion_group, criterion_main};
use ndarray::{ArrayD, IxDyn};

fn bench_dsp_and_mel(c: &mut Criterion) {
    let mut filter = HighPassBiquad::new(16_000.0, 80.0);
    let fbank = KaldiFbank::default();
    let sample_1s: Vec<f32> = (0..16_000)
        .map(|i| (2.0 * PI * 440.0 * (i as f32) / 16_000.0).sin() * 0.25)
        .collect();

    c.bench_function("voice_highpass_and_kaldi_mel_1s", |b| {
        b.iter(|| {
            let mut buf = sample_1s.clone();
            filter.process_in_place(&mut buf);
            let mel = fbank.extract(black_box(&buf), true);
            black_box(mel.shape()[0]);
        });
    });
}

fn bench_pure_nn_int8_matmul(c: &mut Criterion) {
    let a = NnTensor::U8(ArrayD::from_elem(IxDyn(&[1, 64]), 7));
    let w = NnTensor::I8(ArrayD::from_elem(IxDyn(&[64, 64]), -2));
    let attrs = HashMap::new();

    c.bench_function("pure_nn_matmul_integer_64x64", |b| {
        b.iter(|| {
            let out = exec_math_or_nn("MatMulInteger", &[Some(&a), Some(&w)], &attrs)
                .ok()
                .flatten()
                .map(|v| v.len())
                .unwrap_or(0);
            black_box(out);
        });
    });
}

criterion_group!(voice_benches, bench_dsp_and_mel, bench_pure_nn_int8_matmul);
criterion_main!(voice_benches);
