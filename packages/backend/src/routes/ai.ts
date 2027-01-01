import { Router, Request, Response } from 'express';
import { AIService } from '../services/ai';
import { getWSService } from '../services/wsService';
import { aiLimiter, visionLimiter } from '../middleware/rateLimiter';
import { validateAIInfer, validateAIInit, validateVisionAnalyze } from '../middleware/validation';
import logger from '../utils/logger';

const router = Router();
const aiService = new AIService();

// Get AI model status
router.get('/status', async (req: Request, res: Response) => {
  try {
    const status = await aiService.getModelStatus();
    res.json(status);
  } catch (error) {
    logger.error('Failed to get AI model status:', error);
    res.status(500).json({ 
      error: 'Failed to get AI model status',
      details: error instanceof Error ? error.message : 'Unknown error'
    });
  }
});

// Initialize AI model
router.post('/initialize', validateAIInit, async (req: Request, res: Response) => {
  try {
    const { modelPath, modelSize } = req.body;
    await aiService.initialize(modelPath, modelSize);
    logger.info('AI model initialized', { modelSize: modelSize || process.env.MODEL_SIZE || '7B' });
    res.json({ 
      message: 'AI model initialized successfully',
      modelSize: modelSize || process.env.MODEL_SIZE || '7B'
    });
  } catch (error) {
    logger.error('Failed to initialize AI model:', error);
    res.status(500).json({ 
      error: 'Failed to initialize AI model',
      details: error instanceof Error ? error.message : 'Unknown error'
    });
  }
});

// Generate AI inference (with rate limiting)
router.post('/infer', aiLimiter, validateAIInfer, async (req: Request, res: Response) => {
  try {
    const { query, context, requestId } = req.body;
    
    logger.info('AI inference requested', { queryLength: query.length, hasContext: !!context });
    const startTime = Date.now();
    
    const response = await aiService.infer(query, context);
    
    const inferenceTime = Date.now() - startTime;
    logger.info('AI inference completed', { inferenceTime });

    // Broadcast AI response via WebSocket
    const wsService = getWSService();
    if (wsService) {
      wsService.broadcastAIResponse({
        requestId,
        query,
        response: response.text,
        metadata: response.metadata,
        timestamp: Date.now()
      });
    }

    res.json(response);
  } catch (error) {
    logger.error('Failed to generate AI inference:', error);
    res.status(500).json({ 
      error: 'Failed to generate AI inference',
      details: error instanceof Error ? error.message : 'Unknown error'
    });
  }
});

// Stream AI inference (for long responses, with rate limiting)
router.post('/stream', aiLimiter, validateAIInfer, async (req: Request, res: Response) => {
  try {
    const { query, context } = req.body;
    
    logger.info('AI streaming requested', { queryLength: query.length });

    res.setHeader('Content-Type', 'text/event-stream');
    res.setHeader('Cache-Control', 'no-cache');
    res.setHeader('Connection', 'keep-alive');

    await aiService.inferStream(query, context, (chunk) => {
      // Check if response is still writable before writing
      if (!res.writableEnded) {
        res.write(`data: ${JSON.stringify(chunk)}\n\n`);
      }
    });

    // Only send [DONE] and end if response is still writable
    if (!res.writableEnded) {
      res.write('data: [DONE]\n\n');
      res.end();
      logger.info('AI streaming completed');
    }
  } catch (error) {
    logger.error('Failed to stream AI inference:', error);
    
    // If SSE headers are already set, send error as SSE event
    if (res.getHeader('Content-Type') === 'text/event-stream') {
      if (!res.writableEnded) {
        res.write(`data: ${JSON.stringify({ 
          error: 'Failed to stream AI inference',
          details: error instanceof Error ? error.message : 'Unknown error'
        })}\n\n`);
        res.write('data: [DONE]\n\n');
        res.end();
      }
    } else {
      // Otherwise send JSON error response
      res.status(500).json({ 
        error: 'Failed to stream AI inference',
        details: error instanceof Error ? error.message : 'Unknown error'
      });
    }
  }
});

// Analyze a supplied camera frame, or capture the current frame when none is supplied
router.post('/vision/analyze', visionLimiter, validateVisionAnalyze, async (req: Request, res: Response) => {
  try {
    const { prompt, includeContext, image, requestId } = req.body;
    const hasSuppliedImage = typeof image === 'string' && image.length > 0;
    
    logger.info('Vision analysis requested', { includeContext: includeContext !== false, hasSuppliedImage });
    
    // Check if vision model is available
    const hasVision = await aiService.isVisionModelAvailable();
    if (!hasVision) {
      return res.status(503).json({
        error: 'Vision model not available',
        details: 'Run: ollama pull llava:7b'
      });
    }
    
    // A supplied browser frame already has the scene; legacy context fetch only applies to server capture
    let context: { gesture?: any; face?: any } | undefined;
    if (!hasSuppliedImage && includeContext !== false) {
      try {
        const axios = require('axios');
        const VISION_SERVICE_URL = process.env.VISION_SERVICE_URL || 'http://localhost:5001';
        
        const [gestureRes, faceRes] = await Promise.allSettled([
          // vision service's only gesture endpoint — /gesture was removed
          axios.get(`${VISION_SERVICE_URL}/gesture/projector`, { timeout: 2000 }),
          axios.get(`${VISION_SERVICE_URL}/face`, { timeout: 2000 })
        ]);
        
        context = {
          gesture: gestureRes.status === 'fulfilled' ? gestureRes.value.data : null,
          face: faceRes.status === 'fulfilled' ? faceRes.value.data : null
        };
      } catch (error) {
        logger.warn('Failed to fetch context for vision analysis:', error);
        // Continue without context
      }
    }
    
    const imageMimeType = hasSuppliedImage
      ? /^data:([^;]+);base64,/.exec(image)?.[1] ?? 'image/jpeg'
      : 'image/jpeg';
    const response = hasSuppliedImage
      ? await aiService.analyzeImage(image.slice(image.indexOf(',') + 1), prompt, imageMimeType)
      : await aiService.analyzeCurrentFrame(prompt, context);

    // Broadcast AI response via WebSocket
    const wsService = getWSService();
    if (wsService) {
      wsService.broadcastAIResponse({
        requestId,
        query: prompt || 'Vision analysis',
        response: response.text,
        metadata: { ...response.metadata, analysisType: 'vision', context },
        timestamp: Date.now()
      });
    }

    res.json({
      ...response,
      context: context || undefined
    });
  } catch (error) {
    logger.error('Failed to analyze vision:', error);
    res.status(500).json({ 
      error: 'Failed to analyze vision',
      details: error instanceof Error ? error.message : 'Unknown error'
    });
  }
});

// Check if vision model is available
router.get('/vision/status', async (req: Request, res: Response) => {
  try {
    const hasVision = await aiService.isVisionModelAvailable();
    res.json({
      available: hasVision,
      model: hasVision ? 'llava:7b' : null,
      message: hasVision 
        ? 'Vision model ready for image analysis' 
        : 'Vision model not installed. Run: ollama pull llava:7b'
    });
  } catch (error) {
    res.status(500).json({ 
      error: 'Failed to check vision status',
      details: error instanceof Error ? error.message : 'Unknown error'
    });
  }
});

export default router;
