import { body, param, query, validationResult } from 'express-validator';
import { Request, Response, NextFunction } from 'express';
import logger from '../utils/logger';
import { MAX_QUERY_LENGTH } from '../services/cache';

// Middleware to check validation results
export const validate = (req: Request, res: Response, next: NextFunction) => {
  const result = validationResult(req);
  if (!result.isEmpty()) {
    // Omit rejected values so payloads (for example base64 images) never reach logs or responses.
    const errors = result.array().map((error) => {
      const safe = { ...(error as unknown as Record<string, unknown>) };
      delete safe.value;
      return safe;
    });
    logger.warn('Validation failed', { errors, path: req.path });
    return res.status(400).json({
      error: 'Validation failed',
      details: errors
    });
  }
  next();
};

// Optional client-made id, echoed on the WebSocket broadcast so the sender can
// recognise its own answer.
const validateRequestId = body('requestId')
  .optional()
  .isString()
  .bail()
  .matches(/^[A-Za-z0-9_-]{1,64}$/)
  .withMessage('requestId must be 1 to 64 letters, digits, hyphens or underscores');

export const validateTrackingAnalyze = [validateRequestId, validate];

// AI inference validation
export const validateAIInfer = [
  body('query')
    .isString()
    .trim()
    .isLength({ min: 1, max: MAX_QUERY_LENGTH })
    .withMessage(`Query must be between 1 and ${MAX_QUERY_LENGTH} characters`),
  body('context')
    .optional()
    .isObject()
    .withMessage('Context must be an object'),
  validateRequestId,
  validate
];

// Vision analysis validation
export const MAX_VISION_IMAGE_DATA_URL_LENGTH = 4_000_000;
const VISION_IMAGE_MIME_TYPES = ['image/jpeg', 'image/png', 'image/webp'];

export const validateVisionAnalyze = [
  body('image')
    .optional()
    .isString()
    .withMessage('Image must be a base64 data URL string')
    .bail()
    .isLength({ max: MAX_VISION_IMAGE_DATA_URL_LENGTH })
    .withMessage('Image must be at most 4000000 characters')
    .bail()
    .custom((value: string) => {
      const match = /^data:([^;]+);base64,(.*)$/s.exec(value);
      if (!match || !VISION_IMAGE_MIME_TYPES.includes(match[1])) {
        return false;
      }
      const payload = match[2];
      if (payload.length === 0) {
        return false;
      }
      return /^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=|[A-Za-z0-9+/]{4})$/.test(payload);
    })
    .withMessage('Image must be a valid jpeg, png, or webp base64 data URL'),
  body('prompt')
    .optional()
    .isString()
    .withMessage('Prompt must be a string')
    .bail()
    .trim()
    .isLength({ min: 1, max: 1000 })
    .withMessage('Prompt must be between 1 and 1000 characters'),
  body('includeContext')
    .optional()
    .isBoolean({ strict: true })
    .withMessage('includeContext must be a boolean'),
  validateRequestId,
  validate
];

// AI initialization validation
export const validateAIInit = [
  body('modelPath')
    .optional()
    .isString()
    .trim()
    .withMessage('Model path must be a string'),
  body('modelSize')
    .optional()
    .isIn(['7B', '13B', '30B', '70B'])
    .withMessage('Model size must be one of: 7B, 13B, 30B, 70B'),
  validate
];

// Projection mapping validation
export const validateProjectionMapping = [
  body('points')
    .exists()
    .withMessage('Points array is required')
    .isArray({ min: 4, max: 4 })
    .withMessage('Points array must contain exactly 4 points'),
  body('points.*.id')
    .isIn(['topLeft', 'topRight', 'bottomLeft', 'bottomRight'])
    .withMessage('Point id must be one of: topLeft, topRight, bottomLeft, bottomRight'),
  body('points.*.cameraX')
    .isFloat({ min: 0, max: 1 })
    .withMessage('Point cameraX must be a number between 0 and 1'),
  body('points.*.cameraY')
    .isFloat({ min: 0, max: 1 })
    .withMessage('Point cameraY must be a number between 0 and 1'),
  body('createdAt')
    .optional()
    .isISO8601()
    .withMessage('createdAt must be a valid ISO 8601 timestamp'),
  // Custom validation to ensure all required IDs are present
  body('points').custom((points) => {
    if (!Array.isArray(points) || points.length !== 4) {
      return false;
    }
    const requiredIds = ['topLeft', 'topRight', 'bottomLeft', 'bottomRight'];
    const pointIds = points.map((p: any) => p?.id).filter(Boolean);
    const missingIds = requiredIds.filter(id => !pointIds.includes(id));
    if (missingIds.length > 0) {
      throw new Error(`Missing required point IDs: ${missingIds.join(', ')}`);
    }
    const duplicateIds = pointIds.filter((id: string, index: number) => pointIds.indexOf(id) !== index);
    if (duplicateIds.length > 0) {
      throw new Error(`Duplicate point IDs: ${duplicateIds.join(', ')}`);
    }
    return true;
  }),
  // Legacy support: allow calibrationData and transform for backward compatibility
  body('calibrationData')
    .optional()
    .isObject()
    .withMessage('Calibration data must be an object'),
  body('transform')
    .optional()
    .isObject()
    .withMessage('Transform must be an object'),
  validate
];

// Projection content validation
export const validateProjectionContent = [
  body('content')
    .exists()
    .withMessage('Content is required'),
  body('position')
    .optional()
    .isObject()
    .withMessage('Position must be an object'),
  body('style')
    .optional()
    .isObject()
    .withMessage('Style must be an object'),
  validate
];

// Gesture process validation
export const validateGestureProcess = [
  body('type')
    .optional()
    .isString()
    .trim()
    .isIn(['point', 'pinch', 'swipe_left', 'swipe_right', 'grab', 'open_palm', 'unknown'])
    .withMessage('Invalid gesture type'),
  body('position')
    .optional()
    .isObject()
    .withMessage('Position must be an object'),
  body('position.x')
    .optional()
    .isFloat({ min: -1, max: 1 })
    .withMessage('Position x must be between -1 and 1'),
  body('position.y')
    .optional()
    .isFloat({ min: -1, max: 1 })
    .withMessage('Position y must be between -1 and 1'),
  body('confidence')
    .optional()
    .isFloat({ min: 0, max: 1 })
    .withMessage('Confidence must be between 0 and 1'),
  validate
];
