import request from 'supertest';
import express, { Express } from 'express';
import aiRoutes from '../ai';
import { AIService } from '../../services/ai';
import { getWSService } from '../../services/wsService';
import logger from '../../utils/logger';

jest.mock('../../services/wsService', () => ({
  getWSService: jest.fn(() => null),
}));

// Route cases exceed the 10-per-minute limit; limiter wiring stays on the route itself.
jest.mock('../../middleware/rateLimiter', () => {
  const passThrough = (_req: unknown, _res: unknown, next: () => void) => next();
  return { aiLimiter: passThrough, visionLimiter: passThrough };
});

jest.mock('axios', () => ({
  get: jest.fn(),
  post: jest.fn(),
}));

const axios = require('axios');

const VALID_IMAGE = 'data:image/jpeg;base64,/9j/4AAQSkZJRg==';
const EXPECTED_BASE64 = '/9j/4AAQSkZJRg==';

describe('AI Vision Analyze API', () => {
  let app: Express;
  let availabilitySpy: jest.SpyInstance;
  let analyzeImageSpy: jest.SpyInstance;
  let analyzeCurrentFrameSpy: jest.SpyInstance;
  let mockGetWSService: jest.Mock;

  beforeEach(() => {
    jest.clearAllMocks();
    app = express();
    app.use(express.json({ limit: '10mb' }));
    app.use('/api/ai', aiRoutes);

    availabilitySpy = jest.spyOn(AIService.prototype, 'isVisionModelAvailable').mockResolvedValue(true);
    analyzeImageSpy = jest.spyOn(AIService.prototype, 'analyzeImage').mockResolvedValue({
      text: 'A person is waving at the camera.',
      metadata: { inferenceTime: 12, model: 'llava:7b' },
    });
    analyzeCurrentFrameSpy = jest.spyOn(AIService.prototype, 'analyzeCurrentFrame').mockResolvedValue({
      text: 'Captured frame analysis.',
      metadata: { inferenceTime: 20, model: 'llava:7b' },
    });
    axios.get.mockResolvedValue({ data: { hands: [], faces: [] } });
    mockGetWSService = getWSService as jest.Mock;
    mockGetWSService.mockReturnValue(null);
  });

  afterEach(() => {
    jest.restoreAllMocks();
  });

  it('analyzes a supplied browser frame without calling legacy capture or context fetch', async () => {
    const response = await request(app)
      .post('/api/ai/vision/analyze')
      .send({ prompt: 'What is on the wall?', image: VALID_IMAGE })
      .expect(200);

    expect(analyzeImageSpy).toHaveBeenCalledTimes(1);
    expect(analyzeImageSpy).toHaveBeenCalledWith(EXPECTED_BASE64, 'What is on the wall?', 'image/jpeg');
    expect(analyzeCurrentFrameSpy).not.toHaveBeenCalled();
    expect(axios.get).not.toHaveBeenCalled();
    expect(response.body.text).toBe('A person is waving at the camera.');
    expect(response.body.context).toBeUndefined();
  });

  it('accepts png and webp data URLs', async () => {
    await request(app)
      .post('/api/ai/vision/analyze')
      .send({ image: 'data:image/png;base64,iVBORw0KGgo=' })
      .expect(200);

    await request(app)
      .post('/api/ai/vision/analyze')
      .send({ image: 'data:image/webp;base64,UklGRh4AAABXRUJQ' })
      .expect(200);

    expect(analyzeImageSpy).toHaveBeenCalledTimes(2);
    expect(analyzeImageSpy).toHaveBeenNthCalledWith(1, 'iVBORw0KGgo=', undefined, 'image/png');
    expect(analyzeImageSpy).toHaveBeenNthCalledWith(2, 'UklGRh4AAABXRUJQ', undefined, 'image/webp');
  });

  it('preserves prompt-only frame capture with context when no image is supplied', async () => {
    const response = await request(app)
      .post('/api/ai/vision/analyze')
      .send({ prompt: 'Describe the scene', includeContext: true })
      .expect(200);

    expect(analyzeImageSpy).not.toHaveBeenCalled();
    expect(axios.get).toHaveBeenCalledTimes(2);
    expect(analyzeCurrentFrameSpy).toHaveBeenCalledWith(
      'Describe the scene',
      expect.objectContaining({ gesture: { hands: [], faces: [] } })
    );
    expect(response.body.context).toBeDefined();
  });

  it('skips context fetch for prompt-only requests when includeContext is false', async () => {
    await request(app)
      .post('/api/ai/vision/analyze')
      .send({ prompt: 'Describe the scene', includeContext: false })
      .expect(200);

    expect(axios.get).not.toHaveBeenCalled();
    expect(analyzeCurrentFrameSpy).toHaveBeenCalledWith('Describe the scene', undefined);
  });

  it('returns 503 when the vision model is unavailable', async () => {
    availabilitySpy.mockResolvedValueOnce(false);

    await request(app)
      .post('/api/ai/vision/analyze')
      .send({ prompt: 'What is this?', image: VALID_IMAGE })
      .expect(503);

    expect(analyzeImageSpy).not.toHaveBeenCalled();
    expect(analyzeCurrentFrameSpy).not.toHaveBeenCalled();
  });

  it('broadcasts ai_response when a WebSocket service is present', async () => {
    const broadcastAIResponse = jest.fn();
    mockGetWSService.mockReturnValue({ broadcastAIResponse });

    await request(app)
      .post('/api/ai/vision/analyze')
      .send({ prompt: 'What is on the wall?', image: VALID_IMAGE })
      .expect(200);

    expect(broadcastAIResponse).toHaveBeenCalledWith(expect.objectContaining({
      query: 'What is on the wall?',
      response: 'A person is waving at the camera.',
      metadata: expect.objectContaining({ analysisType: 'vision' }),
    }));
  });

  it.each([
    ['plain text', 'not-an-image'],
    ['missing base64 marker', 'data:image/jpeg;notbase64,abcd'],
    ['unsupported svg', 'data:image/svg+xml;base64,PHN2Zz4='],
    ['invalid base64 characters', 'data:image/jpeg;base64,@@@@'],
    ['invalid base64 padding', 'data:image/jpeg;base64,/9j/4AAQ='],
    ['empty payload', 'data:image/jpeg;base64,'],
    ['non-string image', { data: VALID_IMAGE }],
  ])('rejects invalid image: %s', async (_label, image) => {
    const response = await request(app)
      .post('/api/ai/vision/analyze')
      .send({ prompt: 'What is this?', image })
      .expect(400);

    expect(response.body.error).toBe('Validation failed');
    expect(analyzeImageSpy).not.toHaveBeenCalled();
  });

  it('rejects an image over the 4,000,000 character cap without echoing it', async () => {
    const warnSpy = jest.spyOn(logger, 'warn').mockImplementation(() => logger);
    const oversized = `data:image/jpeg;base64,${'A'.repeat(4_000_000)}`;

    const response = await request(app)
      .post('/api/ai/vision/analyze')
      .send({ image: oversized })
      .expect(400);

    expect(response.body.error).toBe('Validation failed');
    expect(response.body.details[0].value).toBeUndefined();
    expect(JSON.stringify(warnSpy.mock.calls)).not.toContain('AAAAAAAA');
    expect(analyzeImageSpy).not.toHaveBeenCalled();
  }, 15000);

  it.each([
    ['empty prompt', ''],
    ['whitespace prompt', '   '],
    ['non-string prompt', 42],
    ['overlong prompt', 'a'.repeat(1001)],
  ])('rejects invalid prompt: %s', async (_label, prompt) => {
    await request(app)
      .post('/api/ai/vision/analyze')
      .send({ prompt, image: VALID_IMAGE })
      .expect(400);

    expect(analyzeImageSpy).not.toHaveBeenCalled();
  });

  it.each([
    ['string', 'false'],
    ['number', 1],
    ['array', [true]],
    ['object', { enabled: true }],
  ])('rejects invalid includeContext: %s', async (_label, includeContext) => {
    await request(app)
      .post('/api/ai/vision/analyze')
      .send({ includeContext })
      .expect(400);

    expect(analyzeCurrentFrameSpy).not.toHaveBeenCalled();
  });

  it('returns a JSON error without a stack trace and does not log image data', async () => {
    const infoSpy = jest.spyOn(logger, 'info').mockImplementation(() => logger);
    const warnSpy = jest.spyOn(logger, 'warn').mockImplementation(() => logger);
    const errorSpy = jest.spyOn(logger, 'error').mockImplementation(() => logger);
    analyzeImageSpy.mockRejectedValueOnce(new Error('vision model crashed'));

    const response = await request(app)
      .post('/api/ai/vision/analyze')
      .send({ prompt: 'What is this?', image: VALID_IMAGE })
      .expect(500);

    expect(response.body.error).toBe('Failed to analyze vision');
    expect(response.body.stack).toBeUndefined();
    expect(JSON.stringify(response.body)).not.toContain('at ');
    const logged = JSON.stringify([
      ...infoSpy.mock.calls,
      ...warnSpy.mock.calls,
      ...errorSpy.mock.calls,
    ]);
    expect(logged).not.toContain(EXPECTED_BASE64);
    expect(logged).not.toContain(VALID_IMAGE);
  });
});
