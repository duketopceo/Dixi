import { generateQueryCacheKey, MAX_QUERY_LENGTH } from '../cache';

describe('generateQueryCacheKey', () => {
  it('keeps the same key for valid queries', () => {
    expect(generateQueryCacheKey('  Hello ', 'm', 'ollama')).toBe('query:1n1e4y:ollama:m');
    expect(generateQueryCacheKey('a'.repeat(MAX_QUERY_LENGTH))).not.toBeNull();
    expect(generateQueryCacheKey('\u{1F600}'.repeat(MAX_QUERY_LENGTH))).not.toBeNull();
  });

  it('refuses to key over-long or non-string queries instead of cutting them', () => {
    expect(generateQueryCacheKey('a'.repeat(2 * MAX_QUERY_LENGTH + 1))).toBeNull();
    expect(generateQueryCacheKey(['hello'] as unknown as string)).toBeNull();
    expect(generateQueryCacheKey({ length: 1e9 } as unknown as string)).toBeNull();
  });
});
