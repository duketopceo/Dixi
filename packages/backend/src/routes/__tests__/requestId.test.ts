import request from 'supertest';
import express from 'express';
import aiRoutes from '../ai';
import trackingRoutes from '../tracking';
import { AIService } from '../../services/ai';
import { getWSService } from '../../services/wsService';

jest.mock('../../services/wsService', () => ({ getWSService: jest.fn() }));
jest.mock('../../middleware/rateLimiter', () => {
  const passThrough = (_req: unknown, _res: unknown, next: () => void) => next();
  return { aiLimiter: passThrough, visionLimiter: passThrough };
});
jest.mock('axios', () => ({ get: jest.fn(async () => ({ data: {} })), post: jest.fn() }));

describe('requestId on AI broadcasts', () => {
  const broadcastAIResponse = jest.fn();
  const app = express();
  app.use(express.json());
  app.use('/api/ai', aiRoutes);
  app.use('/api/tracking', trackingRoutes);

  const routes: [string, object][] = [
    ['/api/ai/infer', { query: 'Hello?' }],
    ['/api/ai/vision/analyze', { prompt: 'Hello?', image: 'data:image/jpeg;base64,/9j/4AAQSkZJRg==' }],
    ['/api/tracking/analyze', { prompt: 'Hello?' }],
  ];

  beforeEach(() => {
    const answer = { text: 'Hi.', metadata: {} } as any;
    broadcastAIResponse.mockReset();
    (getWSService as jest.Mock).mockReturnValue({ broadcastAIResponse });
    jest.spyOn(AIService.prototype, 'infer').mockResolvedValue(answer);
    jest.spyOn(AIService.prototype, 'isVisionModelAvailable').mockResolvedValue(true);
    jest.spyOn(AIService.prototype, 'analyzeImage').mockResolvedValue(answer);
    jest.spyOn(AIService.prototype, 'analyzeCurrentFrame').mockResolvedValue(answer);
  });

  afterEach(() => jest.restoreAllMocks());

  describe.each(routes)('%s', (path, body) => {
    it('echoes a valid id in the broadcast', async () => {
      await request(app).post(path).send({ ...body, requestId: 'abc-123_Z' }).expect(200);
      expect(broadcastAIResponse.mock.calls[0][0].requestId).toBe('abc-123_Z');
    });

    it('still accepts a request without one', async () => {
      await request(app).post(path).send(body).expect(200);
      expect(broadcastAIResponse.mock.calls[0][0].requestId).toBeUndefined();
    });

    it.each(['', 'a'.repeat(65), 'no spaces', '<script>', 42, ['abc']])(
      'rejects %p',
      async (requestId) => {
        await request(app).post(path).send({ ...body, requestId }).expect(400);
        expect(broadcastAIResponse).not.toHaveBeenCalled();
      }
    );
  });
});
