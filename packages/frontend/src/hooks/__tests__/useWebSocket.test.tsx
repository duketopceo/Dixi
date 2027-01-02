import { renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

const { analyzeVisionMock } = vi.hoisted(() => ({ analyzeVisionMock: vi.fn() }));
vi.mock('../../services/api', () => ({ apiService: { analyzeVision: analyzeVisionMock } }));

import { useWebSocket } from '../useWebSocket';
import { useAIStore } from '../../store/aiStore';

class FakeWebSocket {
  static OPEN = 1;
  static last: FakeWebSocket;
  readyState = 0;
  onmessage: ((event: { data: string }) => void) | null = null;
  constructor() {
    FakeWebSocket.last = this;
  }
  close() {}
}

describe('useWebSocket ai_response', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('leaves a newer question processing when an older echo arrives', async () => {
    vi.stubGlobal('WebSocket', FakeWebSocket);
    const { result } = renderHook(() => useWebSocket());
    result.current.connect();

    analyzeVisionMock.mockResolvedValueOnce({ text: 'Old answer.' });
    await useAIStore.getState().askScene('Older?');
    analyzeVisionMock.mockReturnValueOnce(new Promise(() => {}));
    void useAIStore.getState().askScene('Newer?');

    const { onmessage } = FakeWebSocket.last;
    expect(onmessage).toBeTypeOf('function');
    onmessage!({
      data: JSON.stringify({
        type: 'ai_response',
        data: {
          query: 'Older?',
          response: 'Old answer.',
          requestId: analyzeVisionMock.mock.calls[0][2],
          timestamp: 1,
        },
      }),
    });

    expect(useAIStore.getState().isProcessing).toBe(true);
    result.current.disconnect();
  });
});
