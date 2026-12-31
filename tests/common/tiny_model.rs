//! The smallest ONNX model that finds something: one convolution of 1 x 1
//! and a sigmoid. It says 1 where red is well over blue. Written here number
//! by number: nothing was trained nor downloaded.

use prost::Message;
use tract_onnx::pb::{
    tensor_proto::DataType,
    tensor_shape_proto::{dimension::Value, Dimension},
    type_proto, GraphProto, ModelProto, NodeProto, OperatorSetIdProto, TensorProto,
    TensorShapeProto, TypeProto, ValueInfoProto,
};

/// How to talk to it, with an input of `width` by `height`; any multiple of
/// 16 when `free`.
pub fn description(width: usize, height: usize, free: bool) -> String {
    let multiple = if free { r#""multiple_of": 16,"# } else { "" };
    format!(
        r#"{{
  "input": {{ "layout": "nchw", "width": {width}, "height": {height}, {multiple}
    "mean": [0.5, 0.5, 0.5], "std": [0.5, 0.5, 0.5] }},
  "output": {{ "layout": "nchw", "channel": 0, "activation": "none" }}
}}"#
    )
}

fn value(name: &str, sides: [Option<i64>; 4]) -> ValueInfoProto {
    let dim = sides.map(|side| Dimension {
        value: Some(side.map_or(Value::DimParam("any".into()), Value::DimValue)),
        ..Dimension::default()
    });
    let tensor = type_proto::Tensor {
        elem_type: DataType::Float as i32,
        shape: Some(TensorShapeProto { dim: dim.to_vec() }),
    };
    ValueInfoProto {
        name: name.into(),
        r#type: Some(TypeProto {
            value: Some(type_proto::Value::TensorType(tensor)),
            ..TypeProto::default()
        }),
        ..ValueInfoProto::default()
    }
}

fn numbers(name: &str, dims: &[i64], numbers: &[f32]) -> TensorProto {
    TensorProto {
        name: name.into(),
        dims: dims.to_vec(),
        data_type: DataType::Float as i32,
        float_data: numbers.to_vec(),
        ..TensorProto::default()
    }
}

fn node(kind: &str, inputs: &[&str], output: &str) -> NodeProto {
    NodeProto {
        name: kind.into(),
        op_type: kind.into(),
        input: inputs.iter().map(|&name| name.into()).collect(),
        output: vec![output.into()],
        ..NodeProto::default()
    }
}

/// The bytes of the model.
pub fn onnx(width: usize, height: usize, free: bool) -> Vec<u8> {
    let side = |side: usize| (!free).then(|| i64::try_from(side).unwrap());
    let graph = GraphProto {
        name: "tiny".into(),
        node: vec![
            node("Conv", &["picture", "weights", "bias"], "score"),
            node("Sigmoid", &["score"], "mask"),
        ],
        initializer: vec![
            numbers("weights", &[1, 3, 1, 1], &[12.0, 0.0, -12.0]),
            numbers("bias", &[1], &[-6.0]),
        ],
        input: vec![value(
            "picture",
            [Some(1), Some(3), side(height), side(width)],
        )],
        output: vec![value("mask", [Some(1), Some(1), side(height), side(width)])],
        ..GraphProto::default()
    };
    let model = ModelProto {
        ir_version: 8,
        opset_import: vec![OperatorSetIdProto {
            domain: String::new(),
            version: 13,
        }],
        graph: Some(graph),
        ..ModelProto::default()
    };
    model.encode_to_vec()
}
