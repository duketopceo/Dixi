import axios, { AxiosError } from 'axios';

const API_BASE_URL = import.meta.env.VITE_API_URL || 'http://localhost:3001/api';

const api = axios.create({
  baseURL: API_BASE_URL,
  headers: {
    'Content-Type': 'application/json'
  },
  timeout: 30000 // 30 second timeout
});

// Add request/response interceptors for logging
api.interceptors.request.use(
  (config) => {
    const startTime = Date.now();
    (config as any).startTime = startTime;
    
    // Log API request
    if (typeof window !== 'undefined' && (window as any).useLogStore) {
      const { useLogStore } = require('../store/logStore');
      useLogStore.getState().addApiLog({
        timestamp: startTime,
        level: 'info',
        message: `${config.method?.toUpperCase()} ${config.url}`,
        metadata: { method: config.method, url: config.url, params: config.params }
      });
    }
    
    return config;
  },
  (error) => {
    if (typeof window !== 'undefined' && (window as any).useLogStore) {
      const { useLogStore } = require('../store/logStore');
      useLogStore.getState().addApiLog({
        timestamp: Date.now(),
        level: 'error',
        message: `Request error: ${error.message}`,
      });
    }
    return Promise.reject(error);
  }
);

api.interceptors.response.use(
  (response) => {
    const startTime = (response.config as any).startTime;
    const latency = startTime ? Date.now() - startTime : 0;
    
    // Log successful API response
    if (typeof window !== 'undefined' && (window as any).useLogStore) {
      const { useLogStore } = require('../store/logStore');
      useLogStore.getState().addApiLog({
        timestamp: Date.now(),
        level: 'info',
        message: `${response.config.method?.toUpperCase()} ${response.config.url} - ${response.status} (${latency}ms)`,
        metadata: { status: response.status, latency, url: response.config.url }
      });
    }
    
    return response;
  },
  (error) => {
    const startTime = (error.config as any)?.startTime;
    const latency = startTime ? Date.now() - startTime : 0;
    
    // Log API error
    if (typeof window !== 'undefined' && (window as any).useLogStore) {
      const { useLogStore } = require('../store/logStore');
      const status = error.response?.status || 'N/A';
      useLogStore.getState().addApiLog({
        timestamp: Date.now(),
        level: 'error',
        message: `${error.config?.method?.toUpperCase()} ${error.config?.url} - ${status} (${latency}ms): ${error.message}`,
        metadata: { status, latency, url: error.config?.url, error: error.message }
      });
    }
    
    return Promise.reject(error);
  }
);

// Error handling utility
const handleApiError = (error: unknown): never => {
  if (axios.isAxiosError(error)) {
    const axiosError = error as AxiosError<{ error?: string; details?: string }>;
    
    if (axiosError.response) {
      // Server responded with error status
      const message = axiosError.response.data?.error || axiosError.response.data?.details || axiosError.message;
      throw new Error(message || `Server error: ${axiosError.response.status}`);
    } else if (axiosError.request) {
      // Request made but no response received
      throw new Error('No response from server. Please check if the backend is running.');
    } else {
      // Error setting up request
      throw new Error(`Request error: ${axiosError.message}`);
    }
  } else if (error instanceof Error) {
    throw error;
  } else {
    throw new Error('An unknown error occurred');
  }
};

export const apiService = {
  // Gesture endpoints
  async getGestureStatus() {
    try {
      const response = await api.get('/gestures');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async startGestureTracking() {
    try {
      const response = await api.post('/gestures/start');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async stopGestureTracking() {
    try {
      const response = await api.post('/gestures/stop');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  // AI endpoints
  async getAIStatus() {
    try {
      const response = await api.get('/ai/status');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async initializeAI(modelPath?: string, modelSize?: string) {
    try {
      const response = await api.post('/ai/initialize', { modelPath, modelSize });
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async sendAIQuery(query: string, context?: any, requestId?: string) {
    try {
      const response = await api.post('/ai/infer', { query, context, requestId });
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  // Projection endpoints
  async getProjectionStatus() {
    try {
      const response = await api.get('/projection/status');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async getProjectionMapping() {
    try {
      const response = await api.get('/projection/mapping');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async updateProjectionMapping(points: Array<{ id: string; cameraX: number; cameraY: number }>, createdAt?: string) {
    try {
      const payload = {
        points,
        createdAt: createdAt || new Date().toISOString()
      };
      const response = await api.post('/projection/mapping', payload);
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async updateProjectionContent(content: any, position?: any, style?: any) {
    try {
      const response = await api.post('/projection/content', { content, position, style });
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  // Continuous analysis endpoints
  async getContinuousAnalysisStatus() {
    try {
      const response = await api.get('/gestures/continuous-analysis/status');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async toggleContinuousAnalysis(enabled: boolean) {
    try {
      const response = await api.post('/gestures/continuous-analysis/toggle', { enabled });
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  // Manual single gesture analysis
  async triggerManualAnalysis() {
    try {
      const response = await api.post('/gestures/analyze-now');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  // Scene management endpoints
  async saveScene(scene: any, name?: string) {
    try {
      const response = await api.post('/projection/scene', { scene, name });
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async loadScene(sceneId: string) {
    try {
      const response = await api.get(`/projection/scene/${sceneId}`);
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async listScenes() {
    try {
      const response = await api.get('/projection/scenes');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async deleteScene(sceneId: string) {
    try {
      const response = await api.delete(`/projection/scene/${sceneId}`);
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  // Vision AI endpoints
  async analyzeVision(prompt?: string, image?: string, requestId?: string) {
    try {
      const payload: { prompt?: string; image?: string; requestId?: string } = { prompt, requestId };
      if (image) {
        payload.image = image;
      }
      const response = await api.post('/ai/vision/analyze', payload, { timeout: 60000 });
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async getVisionStatus() {
    try {
      const response = await api.get('/ai/vision/status');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  // Face detection endpoints
  async getFaceData() {
    try {
      const response = await api.get('/faces');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async getFaceStatus() {
    try {
      const response = await api.get('/faces/status');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  // Unified tracking endpoints
  async getTrackingData() {
    try {
      const response = await api.get('/tracking');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async analyzeTracking(prompt?: string, requestId?: string) {
    try {
      const response = await api.post('/tracking/analyze', { prompt, requestId }, { timeout: 60000 });
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async startTracking() {
    try {
      const response = await api.post('/tracking/start');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async stopTracking() {
    try {
      const response = await api.post('/tracking/stop');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  // Performance metrics
  async getPerformanceMetrics() {
    try {
      const response = await api.get('/metrics/performance');
      return response.data.performance;
    } catch (error) {
      handleApiError(error);
    }
  },

  // Vision config
  async getVisionConfig() {
    try {
      const response = await api.get('/tracking/config');
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  async updateVisionConfig(config: Record<string, any>) {
    try {
      const response = await api.post('/tracking/config', config);
      return response.data;
    } catch (error) {
      handleApiError(error);
    }
  },

  // Logs
  async getBackendLogs(params?: { level?: string; limit?: number; since?: number; search?: string }) {
    try {
      const response = await api.get('/logs/backend', { params });
      return response.data.logs || [];
    } catch (error) {
      handleApiError(error);
    }
  },

  async getVisionLogs(params?: { level?: string; limit?: number }) {
    try {
      const response = await api.get('/logs/vision', { params });
      return response.data.logs || [];
    } catch (error) {
      handleApiError(error);
    }
  },

  async getLogStats() {
    try {
      const response = await api.get('/logs/stats');
      return response.data.stats;
    } catch (error) {
      handleApiError(error);
    }
  },
};
