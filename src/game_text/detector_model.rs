//! Bardwidth v0.18.0 | Specialize the verified OCR detector's spatial dimensions.

use rten_onnx::onnx::{DataType, ModelProto};

const ORIGINAL: [i64; 2] = [800, 600];
pub(super) const SIZE: [i64; 2] = [384, 640];

/// The caller verifies the pinned original file's size and SHA-256 first.
/// Only input/output spatial dimensions and twelve integer crop endpoints change.
/// Convolution weights, biases, operators and classification thresholds stay intact.
pub(super) fn specialize(data: &[u8]) -> Option<Vec<u8>> {
    let mut model = ModelProto::parse_buf(data).ok()?;
    let graph = model.graph.as_mut()?;
    if graph.input.len() != 1 || graph.output.len() != 1 || !graph.value_info.is_empty() {
        return None;
    }
    for value in graph.input.iter_mut().chain(graph.output.iter_mut()) {
        let shape = value
            .r#type
            .as_mut()?
            .tensor_type
            .as_mut()?
            .shape
            .as_mut()?;
        if shape.dim.len() != 4
            || shape
                .dim
                .iter()
                .any(|dimension| dimension.dim_param.is_some())
            || shape
                .dim
                .iter()
                .map(|dimension| dimension.dim_value)
                .collect::<Vec<_>>()
                != [Some(1), Some(1), Some(ORIGINAL[0]), Some(ORIGINAL[1])]
        {
            return None;
        }
        shape.dim[2].dim_value = Some(SIZE[0]);
        shape.dim[3].dim_value = Some(SIZE[1]);
    }
    // Six decoder stages crop a stride-two transpose convolution to its skip input.
    // The encoder pools with floor division, so each endpoint follows that scale.
    for level in 0..6 {
        let divisor = 1_i64 << (5 - level);
        for (axis, offset) in [(0, 262), (1, 267)] {
            let name = format!("onnx::Slice_{}", offset + level * 20);
            let mut matches = graph
                .initializer
                .iter_mut()
                .filter(|tensor| tensor.name.as_deref() == Some(name.as_str()));
            let tensor = matches.next()?;
            if matches.next().is_some()
                || tensor.data_type != Some(DataType::INT64)
                || tensor.dims != [1]
                || !tensor.int64_data.is_empty()
                || !tensor.external_data.is_empty()
            {
                return None;
            }
            let buffer = tensor.raw_data.as_mut()?.get_mut();
            if buffer.as_slice() != (ORIGINAL[axis] / divisor).to_le_bytes() {
                return None;
            }
            *buffer = (SIZE[axis] / divisor).to_le_bytes().to_vec();
        }
    }
    model.write_buf().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rten_onnx::onnx::{
        AttributeProto, AttributeType, Dimension, GraphProto, NodeProto, OperatorSetIdProto,
        StringStringEntryProto, TensorProto, TensorShapeProto, TypeProto, TypeProtoTensor,
        ValueInfoProto,
    };
    use rten_onnx::protobuf::{EncodeMessage, ValueWriter};
    use std::{cell::RefCell, env, fs, path::Path};

    fn encoded(message: &impl EncodeMessage) -> Vec<u8> {
        let mut bytes = Vec::new();
        message.encode(ValueWriter::new(&mut bytes)).unwrap();
        bytes
    }

    fn fixture() -> ModelProto {
        let value = ValueInfoProto {
            name: Some("image".into()),
            r#type: Some(TypeProto {
                tensor_type: Some(TypeProtoTensor {
                    elem_type: Some(DataType::FLOAT),
                    shape: Some(TensorShapeProto {
                        dim: [1, 1, ORIGINAL[0], ORIGINAL[1]]
                            .map(|value| Dimension {
                                dim_value: Some(value),
                                dim_param: None,
                            })
                            .to_vec(),
                    }),
                }),
                ..Default::default()
            }),
        };
        let mut graph = GraphProto {
            input: vec![value.clone()],
            output: vec![value],
            ..Default::default()
        };
        for level in 0..6 {
            for (axis, offset) in [(0, 262), (1, 267)] {
                graph.initializer.push(TensorProto {
                    dims: vec![1],
                    data_type: Some(DataType::INT64),
                    raw_data: Some(RefCell::new(
                        (ORIGINAL[axis] / (1 << (5 - level))).to_le_bytes().to_vec(),
                    )),
                    name: Some(format!("onnx::Slice_{}", offset + level * 20)),
                    ..Default::default()
                });
            }
        }
        graph.initializer.push(TensorProto {
            dims: vec![2],
            data_type: Some(DataType::FLOAT),
            float_data: vec![0.125, -0.75],
            name: Some("learned.weights".into()),
            ..Default::default()
        });
        graph.node.push(NodeProto {
            name: Some("learned.constant".into()),
            op_type: Some("Constant".into()),
            output: vec!["constant.output".into()],
            attribute: vec![AttributeProto {
                name: Some("value".into()),
                r#type: Some(AttributeType::TENSOR),
                t: Some(TensorProto {
                    dims: vec![1],
                    data_type: Some(DataType::FLOAT),
                    float_data: vec![0.25],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        });
        ModelProto {
            graph: Some(graph),
            ir_version: Some(9),
            producer_name: Some("Bardwidth test fixture".into()),
            producer_version: Some("0.18.0".into()),
            opset_import: vec![OperatorSetIdProto {
                domain: Some(String::new()),
                version: Some(16),
            }],
            metadata_props: vec![StringStringEntryProto {
                key: Some("source".into()),
                value: Some("retained model metadata".into()),
            }],
        }
    }

    fn verify_changes(original: &[u8], specialized: &[u8]) {
        let original = ModelProto::parse_buf(original).unwrap();
        let mut specialized = ModelProto::parse_buf(specialized).unwrap();
        assert_eq!(
            original
                .opset_import
                .iter()
                .map(encoded)
                .collect::<Vec<_>>(),
            specialized
                .opset_import
                .iter()
                .map(encoded)
                .collect::<Vec<_>>()
        );
        let old_graph = original.graph.as_ref().unwrap();
        let new_graph = specialized.graph.as_mut().unwrap();
        assert_eq!(
            old_graph.node.iter().map(encoded).collect::<Vec<_>>(),
            new_graph.node.iter().map(encoded).collect::<Vec<_>>()
        );
        assert_eq!(old_graph.initializer.len(), new_graph.initializer.len());
        let mut changed = 0;
        for (old, new) in old_graph.initializer.iter().zip(&mut new_graph.initializer) {
            assert_eq!(old.name, new.name);
            if encoded(old) == encoded(new) {
                continue;
            }
            let (axis, divisor) = (0..6)
                .flat_map(|level| {
                    [(0, 262), (1, 267)].map(move |(axis, offset)| {
                        (
                            format!("onnx::Slice_{}", offset + level * 20),
                            axis,
                            1_i64 << (5 - level),
                        )
                    })
                })
                .find_map(|(name, axis, divisor)| {
                    (old.name.as_deref() == Some(name.as_str())).then_some((axis, divisor))
                })
                .expect("Only the twelve known crop endpoints may change");
            assert_eq!(old.data_type, Some(DataType::INT64));
            assert_eq!(new.data_type, Some(DataType::INT64));
            assert_eq!(old.dims, [1]);
            assert_eq!(new.dims, [1]);
            let original_bytes = old.raw_data.as_ref().unwrap().borrow();
            assert_eq!(
                original_bytes.as_slice(),
                (ORIGINAL[axis] / divisor).to_le_bytes()
            );
            let replacement = new.raw_data.as_mut().unwrap().get_mut();
            assert_eq!(replacement.as_slice(), (SIZE[axis] / divisor).to_le_bytes());
            *replacement = original_bytes.clone();
            changed += 1;
        }
        assert_eq!(changed, 12);
        assert_eq!(old_graph.input.len(), new_graph.input.len());
        assert_eq!(old_graph.output.len(), new_graph.output.len());
        for (old, new) in old_graph
            .input
            .iter()
            .chain(&old_graph.output)
            .zip(new_graph.input.iter_mut().chain(&mut new_graph.output))
        {
            let old_shape = old
                .r#type
                .as_ref()
                .unwrap()
                .tensor_type
                .as_ref()
                .unwrap()
                .shape
                .as_ref()
                .unwrap();
            let new_shape = new
                .r#type
                .as_mut()
                .unwrap()
                .tensor_type
                .as_mut()
                .unwrap()
                .shape
                .as_mut()
                .unwrap();
            assert_eq!(
                new_shape
                    .dim
                    .iter()
                    .map(|dim| dim.dim_value.unwrap())
                    .collect::<Vec<_>>(),
                [1, 1, SIZE[0], SIZE[1]]
            );
            new_shape.dim[2].dim_value = old_shape.dim[2].dim_value;
            new_shape.dim[3].dim_value = old_shape.dim[3].dim_value;
        }
        // Restore only the permitted fields, then compare every field represented by RTen.
        // This includes nested operator attributes, learned tensors and model metadata.
        assert_eq!(
            original.write_buf().unwrap(),
            specialized.write_buf().unwrap()
        );
    }

    #[test]
    fn specialization_changes_only_known_spatial_constants_and_rejects_other_layouts() {
        let mut model = fixture();
        let original = model.write_buf().unwrap();
        verify_changes(&original, &specialize(&original).unwrap());
        let graph = model.graph.as_mut().unwrap();
        graph.initializer[0].raw_data.as_mut().unwrap().get_mut()[0] = 99;
        assert!(specialize(&model.write_buf().unwrap()).is_none());
        assert!(specialize(b"invalid model").is_none());
        let mut model = fixture();
        model.graph.as_mut().unwrap().initializer.pop();
        model.graph.as_mut().unwrap().initializer.pop();
        assert!(specialize(&model.write_buf().unwrap()).is_none());
    }

    #[test]
    #[ignore = "requires the pinned release detection model"]
    fn verified_detector_specialization_keeps_all_learned_tensors() {
        let directory = env::var_os("BARDWIDTH_TEST_VISION_DIR").unwrap();
        let original = fs::read(Path::new(&directory).join(super::super::DETECTOR.0)).unwrap();
        verify_changes(&original, &specialize(&original).unwrap());
        assert!(super::super::load_engine(Path::new(&directory)).is_some());
    }
}
