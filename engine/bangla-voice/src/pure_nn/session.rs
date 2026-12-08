use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::error::VoiceError;
use crate::pure_nn::ops_math::exec_math_or_nn;
use crate::pure_nn::ops_shape::exec_shape_op;
use crate::pure_nn::proto::{OnnxGraphProto, OnnxModelProto, OnnxNode, OnnxValueInfo};
use crate::pure_nn::tensor::NnTensor;

const MAX_SUBGRAPH_DEPTH: usize = 16;

struct PreparedNode {
    raw: OnnxNode,
    then_branch: Option<Box<PreparedGraph>>,
    else_branch: Option<Box<PreparedGraph>>,
}

struct PreparedGraph {
    nodes: Vec<PreparedNode>,
    constants: HashMap<String, Arc<NnTensor>>,
    output_names: Vec<String>,
    last_consumer: HashMap<String, usize>,
}

/// Self-contained Pure-Rust ONNX neural runtime session (`#![deny(unsafe_code)]`, zero `ort`).
pub struct PureSession {
    prepared: PreparedGraph,
    inputs: Vec<OnnxValueInfo>,
    outputs: Vec<OnnxValueInfo>,
    metadata: HashMap<String, String>,
}

impl PureSession {
    pub fn from_file(path: &Path) -> Result<Self, VoiceError> {
        let model = OnnxModelProto::from_file(path)?;
        let inputs = model.graph.inputs.clone();
        let outputs = model.graph.outputs.clone();
        let prepared = prepare_graph_depth(&model.graph, 0)?;
        Ok(Self {
            prepared,
            inputs,
            outputs,
            metadata: model.metadata,
        })
    }

    pub fn inputs(&self) -> &[OnnxValueInfo] {
        &self.inputs
    }

    pub fn outputs(&self) -> &[OnnxValueInfo] {
        &self.outputs
    }

    pub fn metadata_value(&self, key: &str) -> Option<&str> {
        self.metadata.get(key).map(String::as_str)
    }

    pub fn run(
        &self,
        feed: Vec<(String, NnTensor)>,
    ) -> Result<Vec<(String, NnTensor)>, VoiceError> {
        let outs = run_prepared_depth(&self.prepared, feed, None, 0)?;
        Ok(outs
            .into_iter()
            .map(|(k, v)| (k, Arc::unwrap_or_clone(v)))
            .collect())
    }
}

fn prepare_graph_depth(graph: &OnnxGraphProto, depth: usize) -> Result<PreparedGraph, VoiceError> {
    if depth > MAX_SUBGRAPH_DEPTH {
        return Err(VoiceError::Inference(
            "Subgraph prepare depth limit exceeded".to_owned(),
        ));
    }
    let mut constants = HashMap::with_capacity(graph.initializers.len());
    for init in &graph.initializers {
        constants.insert(init.name.clone(), Arc::new(NnTensor::from_proto(init)?));
    }

    let mut nodes = Vec::with_capacity(graph.nodes.len());
    for node in &graph.nodes {
        if node.op_type == "Constant"
            && let Some(tp) = node.attrs.get("value").and_then(|a| a.t.as_ref())
            && let Some(out_name) = node.outputs.first()
        {
            constants.insert(out_name.clone(), Arc::new(NnTensor::from_proto(tp)?));
            continue;
        }
        let then_branch = if node.op_type == "If" {
            node.attrs
                .get("then_branch")
                .and_then(|a| a.g.as_ref())
                .map(|g| prepare_graph_depth(g, depth + 1))
                .transpose()?
                .map(Box::new)
        } else {
            None
        };
        let else_branch = if node.op_type == "If" {
            node.attrs
                .get("else_branch")
                .and_then(|a| a.g.as_ref())
                .map(|g| prepare_graph_depth(g, depth + 1))
                .transpose()?
                .map(Box::new)
        } else {
            None
        };
        nodes.push(PreparedNode {
            raw: node.clone(),
            then_branch,
            else_branch,
        });
    }

    let output_names: Vec<String> = graph.outputs.iter().map(|o| o.name.clone()).collect();
    let keep_outputs: HashSet<&str> = output_names.iter().map(String::as_str).collect();
    let mut last_consumer = HashMap::new();
    for (idx, pnode) in nodes.iter().enumerate() {
        for inp in &pnode.raw.inputs {
            if !inp.is_empty()
                && !constants.contains_key(inp)
                && !keep_outputs.contains(inp.as_str())
            {
                last_consumer.insert(inp.clone(), idx);
            }
        }
    }

    Ok(PreparedGraph {
        nodes,
        constants,
        output_names,
        last_consumer,
    })
}

fn run_prepared_depth(
    graph: &PreparedGraph,
    feed: Vec<(String, NnTensor)>,
    outer_scope: Option<&[&HashMap<String, Arc<NnTensor>>]>,
    depth: usize,
) -> Result<Vec<(String, Arc<NnTensor>)>, VoiceError> {
    if depth > MAX_SUBGRAPH_DEPTH {
        return Err(VoiceError::Inference(
            "Subgraph execution depth limit exceeded".to_owned(),
        ));
    }
    let mut dynamic: HashMap<String, Arc<NnTensor>> = HashMap::with_capacity(feed.len() + 64);
    for (k, v) in feed {
        dynamic.insert(k, Arc::new(v));
    }

    let total_nodes = graph.nodes.len();
    for (node_idx, pnode) in graph.nodes.iter().enumerate() {
        let node = &pnode.raw;
        let mut held: Vec<Option<Arc<NnTensor>>> = Vec::with_capacity(node.inputs.len());
        let mut refs: Vec<Option<&NnTensor>> = Vec::with_capacity(node.inputs.len());

        for inp in &node.inputs {
            if inp.is_empty() {
                held.push(None);
                continue;
            }
            if let Some(t) = dynamic.get(inp).or_else(|| graph.constants.get(inp)) {
                held.push(Some(Arc::clone(t)));
            } else if let Some(scopes) = outer_scope {
                let found = scopes.iter().rev().find_map(|s| s.get(inp));
                held.push(found.map(Arc::clone));
            } else {
                held.push(None);
            }
        }
        for item in &held {
            refs.push(item.as_deref());
        }

        let produced: Vec<NnTensor> = if node.op_type == "If" {
            let cond_t = refs
                .first()
                .and_then(|o| *o)
                .ok_or_else(|| VoiceError::Inference("Missing If condition".to_owned()))?;
            let cond = cond_t
                .to_bool_owned()
                .iter()
                .copied()
                .next()
                .unwrap_or(false);
            let branch = if cond {
                pnode.then_branch.as_deref()
            } else {
                pnode.else_branch.as_deref()
            }
            .ok_or_else(|| VoiceError::Inference("If node missing prepared branch".to_owned()))?;

            let mut chain: Vec<&HashMap<String, Arc<NnTensor>>> = Vec::new();
            if let Some(prev) = outer_scope {
                chain.extend_from_slice(prev);
            }
            chain.push(&graph.constants);
            chain.push(&dynamic);

            let sub_outs = run_prepared_depth(branch, Vec::new(), Some(&chain), depth + 1)?;
            for (out_name, val) in node.outputs.iter().zip(sub_outs) {
                if !out_name.is_empty() {
                    dynamic.insert(out_name.clone(), val.1);
                }
            }
            Vec::new()
        } else if let Some(out) = exec_math_or_nn(&node.op_type, &refs, &node.attrs)? {
            out
        } else if let Some(out) = exec_shape_op(&node.op_type, &refs, &node.attrs)? {
            out
        } else {
            return Err(VoiceError::Inference(format!(
                "Unsupported pure_nn ONNX operator `{}` (node `{}`)",
                node.op_type, node.name
            )));
        };

        if node.op_type != "If" {
            for (out_name, val) in node.outputs.iter().zip(produced) {
                if !out_name.is_empty() {
                    dynamic.insert(out_name.clone(), Arc::new(val));
                }
            }
        }

        // Release intermediate activations immediately once their final consumer finishes.
        if node_idx + 1 < total_nodes {
            for inp in &node.inputs {
                if let Some(&last_idx) = graph.last_consumer.get(inp)
                    && last_idx <= node_idx
                {
                    dynamic.remove(inp);
                }
            }
        }
    }

    let mut out_pairs = Vec::with_capacity(graph.output_names.len());
    for name in &graph.output_names {
        let val = dynamic
            .remove(name)
            .or_else(|| graph.constants.get(name).map(Arc::clone))
            .ok_or_else(|| VoiceError::Inference(format!("Missing graph output `{name}`")))?;
        out_pairs.push((name.clone(), val));
    }
    Ok(out_pairs)
}
