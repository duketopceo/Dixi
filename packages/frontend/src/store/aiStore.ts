import { create } from 'zustand';
import { apiService } from '../services/api';
import { useTrackingStore } from './trackingStore';
import { useAppStore } from '../app/appStore';

type AIAnalysisType = 'gesture' | 'continuous' | 'query' | 'vision' | 'error';

const AI_ANALYSIS_TYPES: readonly AIAnalysisType[] = [
  'gesture',
  'continuous',
  'query',
  'vision',
  'error',
];

function isAnalysisType(value: unknown): value is AIAnalysisType {
  return typeof value === 'string' && (AI_ANALYSIS_TYPES as readonly string[]).includes(value);
}

interface AIResponse {
  query: string;
  response: string;
  metadata?: any;
  timestamp: number;
  streaming?: boolean;
  analysisType?: AIAnalysisType;
  requestId?: string;
  /** Set on the answer to a question this user asked. */
  fromUser?: boolean;
}

interface ChatMessage {
  id: string;
  query: string;
  response: string;
  timestamp: number;
  metadata?: any;
}

const SCENE_ERROR_FALLBACK =
  'Could not analyze the scene. Check that the backend is running and try again.';

function getSceneErrorMessage(error: unknown): string {
  if (!(error instanceof Error) || !error.message) {
    return SCENE_ERROR_FALLBACK;
  }
  const firstLine = error.message.split('\n')[0].replace(/\s+/g, ' ').trim();
  if (!firstLine || firstLine.length > 200) {
    return SCENE_ERROR_FALLBACK;
  }
  return `Scene analysis failed: ${firstLine}`;
}

// Who may write latestResponse, responseHistory and isProcessing:
// - a user question: only the latest one, through its HTTP result;
// - everything else (auto-analysis, gesture queries, other clients' broadcasts)
//   is background: it never touches isProcessing, and never replaces a pending
//   question or the answer to one while the ask bar is showing it.
let latestUserRequest = 0;
let backgroundStarted = 0;
let backgroundWritten = 0;
// Ids of this client's requests, to recognise their WebSocket broadcasts.
let ownRequestIds: string[] = [];

function backgroundMayWrite(state: { isProcessing: boolean; latestResponse: AIResponse | null }) {
  if (state.isProcessing) return false;
  return !(state.latestResponse?.fromUser && useAppStore.getState().askOpen);
}

/** Registers a request. Call mayWrite once, when its result or error arrives. */
function startRequest(background = false) {
  // Not crypto.randomUUID: it is missing when served over plain HTTP on a LAN.
  const requestId = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
  ownRequestIds = [...ownRequestIds.slice(-49), requestId];

  const userAtStart = background ? latestUserRequest : ++latestUserRequest;
  const order = background ? ++backgroundStarted : 0;
  const mayWrite = () => {
    if (userAtStart !== latestUserRequest) return false;
    if (!background) return true;
    if (order < backgroundWritten || !backgroundMayWrite(useAIStore.getState())) return false;
    backgroundWritten = order;
    return true;
  };

  return { requestId, mayWrite };
}

interface AIStore {
  latestResponse: AIResponse | null;
  responseHistory: AIResponse[];
  chatHistory: ChatMessage[];
  isProcessing: boolean;
  isStreaming: boolean;
  streamingText: string;
  autoAnalysisEnabled: boolean;
  autoAnalysisInterval: number; // in milliseconds
  setLatestResponse: (response: AIResponse) => void;
  updateStreamingResponse: (text: string, metadata?: any) => void;
  setProcessing: (isProcessing: boolean) => void;
  clearResponses: () => void;
  sendQuery: (query: string, context?: any, options?: { background?: boolean }) => Promise<void>;
  sendQueryWithTracking: (query: string, includeFace?: boolean) => Promise<void>;
  /** Resolves false when the result was not applied. */
  analyzeTracking: (prompt?: string, options?: { background?: boolean }) => Promise<boolean>;
  /** Resolves null when a newer request replaced this one. */
  askScene: (prompt: string, image?: string) => Promise<boolean | null>;
  clearResponse: () => void;
  addChatMessage: (query: string, response: string, metadata?: any) => void;
  clearChatHistory: () => void;
  setAutoAnalysis: (enabled: boolean, interval?: number) => void;
  getContextSummary: () => string;
}

export const useAIStore = create<AIStore>((set, get) => ({
  latestResponse: null,
  responseHistory: [],
  chatHistory: [],
  isProcessing: false,
  isStreaming: false,
  streamingText: '',
  autoAnalysisEnabled: false,
  autoAnalysisInterval: 10000, // 10 seconds default
  
  setLatestResponse: (response) => {
    // Our own broadcast repeats the HTTP result, which is the one applied.
    if (response.requestId && ownRequestIds.includes(response.requestId)) return;
    if (!backgroundMayWrite(get())) return;

    const metadataAnalysisType = response.metadata?.analysisType;
    const analysisType =
      response.analysisType ??
      (isAnalysisType(metadataAnalysisType) ? metadataAnalysisType : undefined);
    const normalizedResponse: AIResponse =
      analysisType && analysisType !== response.analysisType
        ? { ...response, analysisType }
        : response;
    const isStreaming = normalizedResponse.streaming === true;
    const finalResponse: AIResponse = {
      ...normalizedResponse,
      streaming: false
    };
    
    set((state) => {
      // Add to chat history if it's a user query (not gesture/continuous analysis)
      const shouldAddToChat = !isStreaming && 
                             finalResponse.analysisType === 'query' && 
                             finalResponse.query && 
                             finalResponse.response;
      
      return {
        latestResponse: isStreaming ? { ...normalizedResponse, response: state.streamingText } : finalResponse,
        responseHistory: isStreaming 
          ? state.responseHistory 
          : [...state.responseHistory.slice(-9), finalResponse],
        chatHistory: shouldAddToChat
          ? [...state.chatHistory.slice(-49), {
              id: `chat-${Date.now()}`,
              query: finalResponse.query,
              response: finalResponse.response,
              timestamp: finalResponse.timestamp,
              metadata: finalResponse.metadata
            }]
          : state.chatHistory,
        isStreaming: isStreaming,
        streamingText: isStreaming ? state.streamingText : ''
      };
    });
  },
  
  updateStreamingResponse: (text: string, metadata?: any) => {
    if (!backgroundMayWrite(get())) return;
    set((state) => {
      const newText = state.streamingText + text;
      return {
        streamingText: newText,
        isStreaming: true,
        latestResponse: state.latestResponse ? {
          ...state.latestResponse,
          response: newText,
          streaming: true,
          metadata: metadata || state.latestResponse.metadata
        } : null
      };
    });
  },
  
  setProcessing: (isProcessing) =>
    set({ isProcessing, isStreaming: false, streamingText: '' }),
  
  clearResponses: () =>
    set({ latestResponse: null, responseHistory: [], streamingText: '', isStreaming: false }),
  
  clearResponse: () =>
    set({ latestResponse: null, streamingText: '', isStreaming: false }),
  
  sendQuery: async (query: string, context?: any, options?: { background?: boolean }) => {
    const background = options?.background === true;
    const { requestId, mayWrite } = startRequest(background);
    if (!background) set({ isProcessing: true });
    try {
      // Get current tracking data for context if not provided
      const currentTracking = useTrackingStore.getState().currentTracking;
      const trackingContext = context || (currentTracking ? {
        hands: currentTracking.hands,
        face: currentTracking.face,
        body: currentTracking.body,
        eyes: currentTracking.eyes
      } : undefined);
      
      const response = await apiService.sendAIQuery(query, trackingContext, requestId);
      
      // Response comes back as { text, metadata }
      const aiResponse: AIResponse = {
        query,
        response: response.text || response.response || '',
        metadata: response.metadata,
        timestamp: Date.now(),
        analysisType: 'query',
        fromUser: !background
      };
      
      set((state) => {
        // Add to chat history for user queries
        const chatMessage = {
          id: `chat-${Date.now()}`,
          query,
          response: aiResponse.response,
          timestamp: aiResponse.timestamp,
          metadata: aiResponse.metadata
        };
        
        const chatHistory = [...state.chatHistory.slice(-49), chatMessage];
        // A superseded question still belongs in the history.
        if (!mayWrite()) return { chatHistory };

        return {
          latestResponse: aiResponse,
          responseHistory: [...state.responseHistory.slice(-9), aiResponse],
          chatHistory,
          ...(background ? {} : { isProcessing: false })
        };
      });
    } catch (error) {
      if (background) throw error;
      if (!mayWrite()) return;
      set({ isProcessing: false });
      throw error;
    }
  },

  sendQueryWithTracking: async (query: string, includeFace: boolean = true) => {
    const { requestId, mayWrite } = startRequest();
    set({ isProcessing: true });
    try {
      // Build context from unified tracking data
      const currentTracking = useTrackingStore.getState().currentTracking;
      
      const context: any = {};
      
      if (currentTracking) {
        // Hands context
        if (currentTracking.hands?.left?.detected || currentTracking.hands?.right?.detected) {
          context.hands = {
            left: currentTracking.hands.left ? {
              gesture: currentTracking.hands.left.gesture,
              position: currentTracking.hands.left.position,
              confidence: currentTracking.hands.left.confidence
            } : null,
            right: currentTracking.hands.right ? {
              gesture: currentTracking.hands.right.gesture,
              position: currentTracking.hands.right.position,
              confidence: currentTracking.hands.right.confidence
            } : null
          };
        }
        
        // Face context
        if (includeFace && currentTracking.face?.detected) {
          context.face = {
            detected: true,
            engagement: currentTracking.face.engagement,
            expressions: currentTracking.face.expressions,
            head_pose: currentTracking.face.head_pose,
            mouth_features: currentTracking.face.mouth_features
          };
        }
        
        // Body context
        if (currentTracking.body?.detected) {
          context.body = {
            posture: currentTracking.body.posture,
            orientation: currentTracking.body.orientation
          };
        }
        
        // Eyes context
        if (currentTracking.eyes) {
          context.eyes = {
            combined_gaze: currentTracking.eyes.combined_gaze,
            attention_score: currentTracking.eyes.attention_score
          };
        }
      }
      
      const response = await apiService.sendAIQuery(query, context, requestId);
      
      const aiResponse: AIResponse = {
        query,
        response: response.text || response.response || '',
        metadata: { ...response.metadata, context },
        timestamp: Date.now(),
        analysisType: 'query',
        fromUser: true
      };
      
      set((state) => {
        const chatMessage = {
          id: `chat-${Date.now()}`,
          query,
          response: aiResponse.response,
          timestamp: aiResponse.timestamp,
          metadata: aiResponse.metadata
        };
        
        const chatHistory = [...state.chatHistory.slice(-49), chatMessage];
        // A superseded question still belongs in the history.
        if (!mayWrite()) return { chatHistory };

        return {
          latestResponse: aiResponse,
          responseHistory: [...state.responseHistory.slice(-9), aiResponse],
          chatHistory,
          isProcessing: false
        };
      });
    } catch (error) {
      if (!mayWrite()) return;
      set({ isProcessing: false });
      throw error;
    }
  },

  analyzeTracking: async (prompt?: string, options?: { background?: boolean }) => {
    const background = options?.background === true;
    const { requestId, mayWrite } = startRequest(background);
    if (!background) set({ isProcessing: true });
    try {
      const response = await apiService.analyzeTracking(prompt, requestId);
      if (!mayWrite()) return false;
      
      const aiResponse: AIResponse = {
        query: prompt || 'Analyze current scene',
        response: response.analysis?.text || response.analysis?.response || '',
        metadata: {
          ...response.analysis?.metadata,
          context: response.context,
          analysisType: 'combined_vision_tracking'
        },
        timestamp: Date.now(),
        analysisType: 'continuous',
        fromUser: !background
      };
      
      set((state) => ({
        latestResponse: aiResponse,
        responseHistory: [...state.responseHistory.slice(-9), aiResponse],
        ...(background ? {} : { isProcessing: false })
      }));
      return true;
    } catch (error) {
      if (background) throw error;
      if (!mayWrite()) return false;
      set({ isProcessing: false });
      throw error;
    }
  },

  setAutoAnalysis: (enabled: boolean, interval?: number) => {
    set({
      autoAnalysisEnabled: enabled,
      autoAnalysisInterval: interval || get().autoAnalysisInterval
    });
  },

  askScene: async (prompt: string, image?: string) => {
    const trimmedPrompt = prompt.trim();
    if (!trimmedPrompt) {
      return false;
    }

    const { requestId, mayWrite } = startRequest();
    set({ isProcessing: true, isStreaming: false, streamingText: '' });
    try {
      const response = await apiService.analyzeVision(trimmedPrompt, image, requestId);
      if (!mayWrite()) return null;
      const text = response?.text || response?.response || '';
      if (!text) {
        throw new Error('The vision model returned an empty response.');
      }
      const aiResponse: AIResponse = {
        query: trimmedPrompt,
        response: text,
        metadata: { ...(response?.metadata ?? {}), analysisType: 'vision' },
        timestamp: Date.now(),
        analysisType: 'vision',
        fromUser: true
      };
      set((state) => ({
        latestResponse: aiResponse,
        responseHistory: [...state.responseHistory.slice(-9), aiResponse],
        isProcessing: false,
        isStreaming: false,
        streamingText: ''
      }));
      return true;
    } catch (error) {
      if (!mayWrite()) return null;
      const errorResponse: AIResponse = {
        query: trimmedPrompt,
        response: getSceneErrorMessage(error),
        metadata: { analysisType: 'vision' },
        timestamp: Date.now(),
        analysisType: 'error',
        fromUser: true
      };
      set((state) => ({
        latestResponse: errorResponse,
        responseHistory: [...state.responseHistory.slice(-9), errorResponse],
        isProcessing: false,
        isStreaming: false,
        streamingText: ''
      }));
      return false;
    }
  },

  getContextSummary: () => {
    return useTrackingStore.getState().getContextSummary();
  },
  
  addChatMessage: (query: string, response: string, metadata?: any) => {
    set((state) => ({
      chatHistory: [...state.chatHistory.slice(-49), {
        id: `chat-${Date.now()}`,
        query,
        response,
        timestamp: Date.now(),
        metadata
      }]
    }));
  },
  
  clearChatHistory: () => {
    set({ chatHistory: [] });
  }
}));
