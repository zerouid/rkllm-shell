// ============================================
// API Configuration (rkllm-shell)
// Relative API calls — same-origin, no CORS
// ============================================

function normalizeApiBase(apiBase) {
    if (!apiBase) return '';
    return apiBase.trim().replace(/\/+$/, '');
}

const API_BASE = normalizeApiBase(localStorage.getItem('broke_api_base') || '');
const API_KEY = localStorage.getItem('broke_api_key') || '';

function buildApiUrl(path) {
    const normalizedPath = path.startsWith('/') ? path : `/${path}`;
    const baseRoot = API_BASE.endsWith('/v1') ? API_BASE.slice(0, -3) : API_BASE;

    if (normalizedPath === '/v1' || normalizedPath.startsWith('/v1/')) {
        return `${baseRoot}/v1${normalizedPath.slice(3)}`;
    }

    return `${baseRoot}${normalizedPath}`;
}

let serverCapabilities = {
    hasDebugEndpoints: false,
    hasComplexityEndpoint: false,
    hasModelsDebugEndpoint: false,
    hasVoteEndpoint: false,
    hasStandardModelsEndpoint: false,
    requiresApiKey: false
};

const CAPABILITY_CACHE_KEY = 'broke_server_capabilities';
const CAPABILITY_CACHE_TIMESTAMP_KEY = 'broke_server_capabilities_timestamp';
const CACHE_DURATION = 5 * 60 * 1000;

function loadCachedCapabilities() {
    try {
        const cachedData = sessionStorage.getItem(CAPABILITY_CACHE_KEY);
        const cacheTimestamp = sessionStorage.getItem(CAPABILITY_CACHE_TIMESTAMP_KEY);
        if (cachedData && cacheTimestamp) {
            const timestamp = parseInt(cacheTimestamp);
            const now = Date.now();
            if (now - timestamp < CACHE_DURATION) {
                const cached = JSON.parse(cachedData);
                if (!cached || typeof cached !== 'object' || !cached.apiBase || !cached.capabilities) {
                    sessionStorage.removeItem(CAPABILITY_CACHE_KEY);
                    sessionStorage.removeItem(CAPABILITY_CACHE_TIMESTAMP_KEY);
                    return false;
                }
                if (cached.apiBase !== API_BASE) {
                    sessionStorage.removeItem(CAPABILITY_CACHE_KEY);
                    sessionStorage.removeItem(CAPABILITY_CACHE_TIMESTAMP_KEY);
                    return false;
                }
                serverCapabilities = {
                    hasDebugEndpoints: false,
                    hasComplexityEndpoint: false,
                    hasModelsDebugEndpoint: false,
                    hasVoteEndpoint: false,
                    hasStandardModelsEndpoint: false,
                    requiresApiKey: false
                };
                serverCapabilities = { ...serverCapabilities, ...cached.capabilities };
                return true;
            } else {
                sessionStorage.removeItem(CAPABILITY_CACHE_KEY);
                sessionStorage.removeItem(CAPABILITY_CACHE_TIMESTAMP_KEY);
            }
        }
    } catch (error) {
        console.warn('Error loading cached capabilities:', error);
    }
    return false;
}

function saveCachedCapabilities() {
    try {
        sessionStorage.setItem(CAPABILITY_CACHE_KEY, JSON.stringify({
            apiBase: API_BASE,
            capabilities: serverCapabilities
        }));
        sessionStorage.setItem(CAPABILITY_CACHE_TIMESTAMP_KEY, Date.now().toString());
    } catch (error) {
        console.warn('Error caching capabilities:', error);
    }
}

window.detectServerCapabilities = async function() {
    if (loadCachedCapabilities()) {
        console.log('✅ Using cached server capabilities');
        return;
    }

    console.log('🔍 Detecting server capabilities...');

    serverCapabilities = {
        hasDebugEndpoints: false,
        hasComplexityEndpoint: false,
        hasModelsDebugEndpoint: false,
        hasVoteEndpoint: false,
        hasStandardModelsEndpoint: false,
        requiresApiKey: false
    };

    try {
        const modelsResponse = await fetch(buildApiUrl('/v1/models'));
        if (modelsResponse.ok) {
            console.log('✅ Standard OpenAI-compatible server detected');
            serverCapabilities.hasStandardModelsEndpoint = true;
            serverCapabilities.hasDebugEndpoints = false;
            serverCapabilities.hasComplexityEndpoint = false;
            serverCapabilities.hasModelsDebugEndpoint = false;
            serverCapabilities.hasVoteEndpoint = false;
            serverCapabilities.requiresApiKey = false;
            console.log('🌐 Standard server mode: Model selector enabled, /v1/* endpoints active');
        } else {
            const response = await fetch(buildApiUrl('/debug/models'), {
                headers: { 'X-API-Key': API_KEY }
            });
            if (response.ok) {
                console.log('✅ BROKE cluster detected');
                serverCapabilities.hasDebugEndpoints = true;
                serverCapabilities.hasComplexityEndpoint = true;
                serverCapabilities.hasModelsDebugEndpoint = true;
                serverCapabilities.hasVoteEndpoint = true;
                serverCapabilities.requiresApiKey = true;
                serverCapabilities.hasStandardModelsEndpoint = false;
                console.log('🔧 BROKE cluster mode: Debug panel enabled');
            } else {
                console.log('❌ No server detected');
            }
        }
    } catch (error) {
        console.log('💥 Server detection failed:', error);
        serverCapabilities.hasStandardModelsEndpoint = true;
        serverCapabilities.hasDebugEndpoints = false;
    }

    console.log('📊 Final server capabilities:', serverCapabilities);
    saveCachedCapabilities();
};

window.refreshServerCapabilities = function() {
    sessionStorage.removeItem(CAPABILITY_CACHE_KEY);
    sessionStorage.removeItem(CAPABILITY_CACHE_TIMESTAMP_KEY);
    return window.detectServerCapabilities();
};

async function fetchWithAuth(url, options = {}) {
    const method = (options.method || 'GET').toUpperCase();
    const hasBody = options.body !== undefined && options.body !== null;
    const mergedHeaders = { ...(options.headers || {}) };

    if (hasBody && !('Content-Type' in mergedHeaders) && !('content-type' in mergedHeaders)) {
        mergedHeaders['Content-Type'] = 'application/json';
    }

    if (serverCapabilities.requiresApiKey && !('X-API-Key' in mergedHeaders)) {
        mergedHeaders['X-API-Key'] = API_KEY;
    }

    return fetch(url, { ...options, method, headers: mergedHeaders });
}

async function checkAPIHealth() {
    try {
        const response = await fetchWithAuth(buildApiUrl('/healthz'));
        if (response.ok) return await response.json();
    } catch (error) { /* fallback below */ }

    try {
        const response = await fetchWithAuth(buildApiUrl('/v1/models'));
        if (response.ok) {
            const data = await response.json();
            return { status: 'ok', service: 'OpenAI-compatible API', models: data.data ? data.data.length : 0 };
        }
    } catch (error) { /* fall through */ }

    throw new Error('API server not reachable - please start your backend server');
}

function estimateComplexityClientSide(prompt) {
    const wordCount = prompt.split(/\s+/).length;
    const charCount = prompt.length;
    const hasCode = /```|function|class|def|import|const|let|var/.test(prompt);
    const hasMath = /\d+[\+\-\*\/]|equation|formula|calculate/.test(prompt.toLowerCase());
    const hasAnalysis = /analyze|explain|compare|evaluate|assess/.test(prompt.toLowerCase());

    let complexity = Math.min(0.9, charCount / 1000);
    if (hasCode) complexity = Math.max(0.5, complexity);
    if (hasMath) complexity = Math.max(0.4, complexity);
    if (hasAnalysis) complexity = Math.max(0.6, complexity);

    let tier = 'fast';
    if (complexity >= 0.85) tier = 'premium';
    else if (complexity >= 0.4) tier = 'balanced';

    return {
        complexity_score: complexity,
        predicted_tier: tier,
        estimated_tokens: Math.max(50, wordCount * 2),
        features_detected: { has_code: hasCode, has_math: hasMath, has_analysis: hasAnalysis }
    };
}

async function getComplexityPrediction(prompt) {
    if (!serverCapabilities.hasComplexityEndpoint) return null;
    try {
        const response = await fetchWithAuth(buildApiUrl('/debug/complexity'), {
            method: 'POST', body: JSON.stringify({ prompt: prompt })
        });
        if (response.ok) return await response.json();
        console.warn('Complexity prediction failed');
        return null;
    } catch (error) {
        console.warn('Complexity prediction error:', error);
        return null;
    }
}

const modelContextLengths = new Map();

function getModelContextLength(modelId) {
    return modelContextLengths.get(modelId) || null;
}
window.getModelContextLength = getModelContextLength;

async function loadAvailableModels() {
    console.log('📋 loadAvailableModels called');

    try {
        if (serverCapabilities.hasModelsDebugEndpoint) {
            const response = await fetchWithAuth(buildApiUrl('/debug/models'));
            if (response.ok) {
                const data = await response.json();
                console.log('✅ Debug models loaded:', data.models?.length, 'models');
                return data;
            }
        }

        if (serverCapabilities.hasStandardModelsEndpoint && !serverCapabilities.hasDebugEndpoints) {
            const response = await fetch(buildApiUrl('/v1/models'));
            if (response.ok) {
                const data = await response.json();
                const models = data.data || [];
                const modelsByTier = { fast: [], balanced: [], premium: [] };

                models.forEach(model => {
                    const modelId = model.id;
                    const modelName = modelId.replace('mlx-community/', '');
                    if (model.context_length) modelContextLengths.set(modelId, model.context_length);
                    if (modelName.includes('mini') || modelName.includes('3b') || modelName.includes('4b')) {
                        modelsByTier.fast.push(modelId);
                    } else if (modelName.includes('7b') || modelName.includes('8b') || modelName.includes('medium')) {
                        modelsByTier.balanced.push(modelId);
                    } else {
                        modelsByTier.premium.push(modelId);
                    }
                });

                if (modelsByTier.fast.length === 0 && modelsByTier.balanced.length === 0 && modelsByTier.premium.length === 0) {
                    models.forEach(model => modelsByTier.balanced.push(model.id));
                }

                return { models: models.map(m => m.id), models_by_tier: modelsByTier };
            }
        }
    } catch (error) {
        console.warn('💥 Model loading error:', error);
    }
    return null;
}

async function submitVote(requestId, voteType, rating = null) {
    if (!serverCapabilities.hasVoteEndpoint) {
        console.log('Vote (client-side only):', { session_id: requestId, vote: voteType, rating: rating });
        return true;
    }
    try {
        const body = { session_id: requestId, vote: voteType, timestamp: new Date().toISOString() };
        if (rating !== null) body.rating = rating;
        const response = await fetchWithAuth(`${API_BASE}/debug/vote`, { method: 'POST', body: JSON.stringify(body) });
        return response.ok;
    } catch (error) {
        console.log('Vote submission failed:', error);
        return true;
    }
}

async function transcribeAudio(file, model, options = {}) {
    const formData = new FormData();
    formData.append('file', file);
    formData.append('model', model);
    if (options.language) formData.append('language', options.language);
    formData.append('response_format', options.response_format || 'json');
    if (options.temperature !== undefined) formData.append('temperature', options.temperature.toString());

    try {
        const headers = {};
        if (serverCapabilities.requiresApiKey) headers['X-API-Key'] = API_KEY;
        const response = await fetch(buildApiUrl('/v1/audio/transcriptions'), { method: 'POST', body: formData, headers: headers });
        if (!response.ok) {
            const errorData = await response.json().catch(() => ({}));
            const errorMsg = errorData.error?.message || errorData.message || errorData.detail || '';
            if (errorMsg.toLowerCase().includes('not a') && errorMsg.toLowerCase().includes('transcription')) {
                console.log('[AUDIO] Model is not a transcription model, will fallback to chat');
                return null;
            }
            throw new Error(errorMsg || `HTTP ${response.status}: ${response.statusText}`);
        }
        return await response.json();
    } catch (error) {
        if (error.message.includes('not a') && error.message.includes('transcription')) return null;
        throw error;
    }
}

async function createChatCompletion(requestBody) {
    const response = await fetchWithAuth(buildApiUrl('/v1/chat/completions'), {
        method: 'POST', body: JSON.stringify(requestBody)
    });

    if (!response.ok) {
        const hasImages = requestBody.messages?.some(msg =>
            Array.isArray(msg.content) && msg.content.some(part => part.type === 'image_url')
        );
        let imageCount = 0;
        if (hasImages) {
            requestBody.messages.forEach(msg => {
                if (Array.isArray(msg.content)) {
                    imageCount += msg.content.filter(part => part.type === 'image_url').length;
                }
            });
        }

        const requestId = response.headers.get('X-Request-ID');
        if (requestId) console.log(`[API Error] X-Request-ID: ${requestId}`);

        let errorMessage = `HTTP ${response.status}: ${response.statusText}`;
        if (response.status === 507) errorMessage = 'Insufficient Memory: Model too large for available RAM. Try a smaller quantized model.';

        try {
            const errorData = await response.json();
            if (errorData.status === 'error' && errorData.error?.type) {
                const err = errorData.error;
                const typeLabels = {
                    'validation_error': 'Validation Error', 'model_not_found': 'Model Not Found',
                    'internal_error': 'Internal Error', 'server_shutdown': 'Server Shutdown',
                    'insufficient_memory': 'Insufficient Memory', 'access_denied': 'Access Denied',
                    'ambiguous_match': 'Ambiguous Match', 'download_failed': 'Download Failed'
                };
                errorMessage = `${typeLabels[err.type] || err.type}: ${err.message}`;
                if (err.retryable) errorMessage += ' (retryable)';
                if (errorData.request_id) console.log(`[API] Request-ID: ${errorData.request_id}`);
            } else if (errorData.error?.message) errorMessage = errorData.error.message;
            else if (errorData.error) errorMessage = errorData.error;
            else if (errorData.detail) errorMessage = errorData.detail;
            else if (errorData.message) errorMessage = errorData.message;

            if (response.status === 400 && hasImages) {
                const imageContext = `\n\n[Request contained ${imageCount} image(s)]`;
                if (errorMessage.toLowerCase().includes('payload') || (errorMessage.toLowerCase().includes('request') && errorMessage.toLowerCase().includes('large'))) {
                    errorMessage += imageContext + '\nTip: Image payload too large.';
                } else if (errorMessage.toLowerCase().includes('token') || errorMessage.toLowerCase().includes('context')) {
                    errorMessage += imageContext + '\nTip: Images exceed model context window.';
                } else if (errorMessage.toLowerCase().includes('image')) {
                    errorMessage += imageContext + '\nTip: Check image format and size limits.';
                } else {
                    errorMessage += imageContext + '\nTip: This error may be related to the uploaded images.';
                }
            }
        } catch (e) {
            console.warn('[API] Could not parse error response as JSON:', e);
        }
        throw new Error(errorMessage);
    }

    return response;
}

function setupPeriodicHealthCheck(callback) {
    setInterval(async () => {
        try {
            const healthData = await checkAPIHealth();
            callback(true, healthData);
        } catch (error) {
            callback(false, null);
        }
    }, 30000);
}
