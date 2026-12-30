//! Hand landmark crop, inference, and mapping back into image space.

use std::collections::BTreeMap;

use dixi_core::landmarks::{LANDMARK_COUNT, Landmark};

use super::decode::{CropResult, HAND_INPUT, crop_and_pad};
use super::{HandError, PalmCandidate};
use crate::frame::Frame;
use crate::imageops::{RotationMatrix, resize_area, rgb_to_f32, warp_affine};
use crate::models::ModelId;
use crate::runtime::{LoadedModel, ModelOutput};

/// Raw mapped hand landmarks and model confidence.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HandPose {
    pub landmarks: Vec<Landmark>,
    pub confidence: f64,
}

struct HandInput {
    data: Vec<f32>,
    rotated_bbox: [i32; 4],
    rotation: RotationMatrix,
    pad_bias: [i32; 2],
}

fn invalid(output: &str, reason: String) -> HandError {
    HandError::InvalidOutput {
        model: ModelId::HandLandmarks,
        output: output.to_string(),
        reason,
    }
}

fn prepare_input(frame: &Frame, palm: &PalmCandidate) -> Result<HandInput, HandError> {
    let width = frame.width as usize;
    let height = frame.height as usize;
    let bbox = [
        [f64::from(palm.bbox[0]), f64::from(palm.bbox[1])],
        [f64::from(palm.bbox[2]), f64::from(palm.bbox[3])],
    ];
    let first = crop_and_pad(&frame.rgb, width, height, bbox, true)?;
    let pad_bias = first.bias;
    let bias_f = [f64::from(pad_bias[0]), f64::from(pad_bias[1])];
    let local_bbox = [
        [
            f64::from(first.bbox[0]) - bias_f[0],
            f64::from(first.bbox[1]) - bias_f[1],
        ],
        [
            f64::from(first.bbox[2]) - bias_f[0],
            f64::from(first.bbox[3]) - bias_f[1],
        ],
    ];
    let mut palm_landmarks = [[0.0_f64; 2]; 7];
    for (out, source) in palm_landmarks.iter_mut().zip(palm.landmarks.iter()) {
        out[0] = f64::from(source[0]) - bias_f[0];
        out[1] = f64::from(source[1]) - bias_f[1];
    }
    let p1 = palm_landmarks[0];
    let p2 = palm_landmarks[2];
    let mut radians = std::f64::consts::FRAC_PI_2 - (-(p2[1] - p1[1])).atan2(p2[0] - p1[0]);
    radians -=
        std::f64::consts::TAU * ((radians + std::f64::consts::PI) / std::f64::consts::TAU).floor();
    let angle = radians.to_degrees();
    let center = [
        (local_bbox[0][0] + local_bbox[1][0]) / 2.0,
        (local_bbox[0][1] + local_bbox[1][1]) / 2.0,
    ];
    let rotation = RotationMatrix::new(center, angle);
    let rotated_image = warp_affine(&first.rgb, first.width, first.height, &rotation);
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for point in palm_landmarks {
        let rotated = rotation.apply(point);
        min[0] = min[0].min(rotated[0]);
        min[1] = min[1].min(rotated[1]);
        max[0] = max[0].max(rotated[0]);
        max[1] = max[1].max(rotated[1]);
    }
    let rotated_box = [[min[0], min[1]], [max[0], max[1]]];
    let crop: CropResult = crop_and_pad(
        &rotated_image,
        first.width,
        first.height,
        rotated_box,
        false,
    )?;
    let resized = resize_area(&crop.rgb, crop.width, crop.height, HAND_INPUT, HAND_INPUT);
    Ok(HandInput {
        data: rgb_to_f32(&resized),
        rotated_bbox: crop.bbox,
        rotation,
        pad_bias,
    })
}

fn tensor<'a>(
    outputs: &'a BTreeMap<String, ModelOutput>,
    name: &str,
    expected: usize,
) -> Result<&'a [f32], HandError> {
    let output = outputs
        .get(name)
        .ok_or_else(|| invalid(name, "output is missing".into()))?;
    if output.data.len() != expected {
        return Err(invalid(
            name,
            format!("expected {expected} values, found {}", output.data.len()),
        ));
    }
    Ok(&output.data)
}

fn map_landmarks(
    raw: &[f32],
    input: &HandInput,
    frame_width: u32,
    frame_height: u32,
) -> Result<Vec<Landmark>, HandError> {
    let x1 = f64::from(input.rotated_bbox[0]);
    let y1 = f64::from(input.rotated_bbox[1]);
    let x2 = f64::from(input.rotated_bbox[2]);
    let y2 = f64::from(input.rotated_bbox[3]);
    let scale_x = (x2 - x1) / HAND_INPUT as f64;
    let scale_y = (y2 - y1) / HAND_INPUT as f64;
    let max_scale = scale_x.max(scale_y);
    let angle = input.rotation.b.atan2(input.rotation.a).to_degrees();
    let zero = RotationMatrix::new([0.0, 0.0], angle);
    let a = zero.a;
    let b = zero.b;
    let inv_translation = [
        -a * input.rotation.tx + b * input.rotation.ty,
        -b * input.rotation.tx - a * input.rotation.ty,
    ];
    let center_rotated = [(x1 + x2) / 2.0, (y1 + y2) / 2.0];
    let original_center = [
        a * center_rotated[0] - b * center_rotated[1] + inv_translation[0],
        b * center_rotated[0] + a * center_rotated[1] + inv_translation[1],
    ];
    let frame_w = f64::from(frame_width);
    let frame_h = f64::from(frame_height);
    let mut landmarks = Vec::with_capacity(LANDMARK_COUNT);
    for index in 0..LANDMARK_COUNT {
        let base = index * 3;
        let local_x = (f64::from(raw[base]) - HAND_INPUT as f64 / 2.0) * max_scale;
        let local_y = (f64::from(raw[base + 1]) - HAND_INPUT as f64 / 2.0) * max_scale;
        let local_z = f64::from(raw[base + 2]) * max_scale;
        // Undo the crop rotation with the inverse 2x2 linear transform.
        let rotated_x = a * local_x - b * local_y;
        let rotated_y = b * local_x + a * local_y;
        let x = rotated_x + original_center[0] + f64::from(input.pad_bias[0]);
        let y = rotated_y + original_center[1] + f64::from(input.pad_bias[1]);
        landmarks.push(Landmark::new(x / frame_w, y / frame_h, local_z / frame_w));
    }
    Ok(landmarks)
}

/// Runs the hand landmark model for one palm candidate.
pub(crate) fn detect(
    model: &LoadedModel,
    frame: &Frame,
    palm: &PalmCandidate,
) -> Result<Option<HandPose>, HandError> {
    let input = prepare_input(frame, palm)?;
    let outputs = model.run(&input.data)?;
    let coordinates = tensor(&outputs, "Identity", LANDMARK_COUNT * 3)?;
    let confidence = f64::from(*tensor(&outputs, "Identity_1", 1)?.first().unwrap_or(&0.0));
    if confidence.is_nan() || confidence < 0.8 {
        return Ok(None);
    }
    let landmarks = map_landmarks(coordinates, &input, frame.width, frame.height)?;
    Ok(Some(HandPose {
        landmarks,
        confidence,
    }))
}
