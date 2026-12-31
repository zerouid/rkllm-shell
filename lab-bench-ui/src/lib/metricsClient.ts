// RKLLM runtime metrics client for Lab Bench.
//
// Wraps the /props endpoint which returns JSON with rich runtime properties:
//   GET {baseUrl}/props
//
// All requests send `Authorization: Bearer <token>` when a token is
// configured (per AGENTS.md Project Rules).

export type { RuntimeProps } from '../types';

export interface MetricsClientOptions {
  baseUrl: string;
  token: string;
}

function baseUrlFor(options: MetricsClientOptions): string {
  // Same-origin by default (UI and API served by the same service).
  // Return baseUrl without trailing slash, or empty string for relative URLs.
  if (!options.baseUrl.trim()) return '';
  return options.baseUrl.endsWith('/')
    ? options.baseUrl.slice(0, -1)
    : options.baseUrl;
}

function authHeaders(options: MetricsClientOptions): HeadersInit {
  const headers: HeadersInit = {
    'Content-Type': 'application/json',
  };
  if (options.token) {
    headers['Authorization'] = `Bearer ${options.token}`;
  }
  return headers;
}

/** Fetch runtime properties from GET /props. */
export async function fetchRuntimeProps(
  options: MetricsClientOptions
): Promise<RuntimeProps | null> {
  const url = `${baseUrlFor(options)}/props`;
  try {
    const response = await fetch(url, {
      method: 'GET',
      headers: authHeaders(options),
    });
    if (!response.ok) {
      return null;
    }
    return (await response.json()) as RuntimeProps;
  } catch {
    return null;
  }
}
