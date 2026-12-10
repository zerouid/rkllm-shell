// Chat state variables
let currentTypingIndicator = null;
let currentBotMessage = null;
let sessionStartTime = null;
let lastRoutingInfo = null;
let rawOutputBuffer = "";
let userVotes = new Map();

// One-time cleanup: Remove legacy localStorage data (migrated to sessionStorage in v0.1.5)
if (localStorage.getItem('broke_chat_history') || localStorage.getItem('broke_selected_model')) {
    console.log('[CLEANUP] Removing legacy localStorage data...');
    localStorage.removeItem('broke_chat_history');
    localStorage.removeItem('broke_selected_model');
    console.log('[CLEANUP] Legacy data removed');
}

let conversationHistory = JSON.parse(sessionStorage.getItem('broke_chat_history') || '[]');
let lastSelectedModel = sessionStorage.getItem('broke_selected_model') || '';

// Streaming control
let currentReader = null;
let currentController = null;
let isStreaming = false;

function sanitizeHistoryForStorage(history) {
    return history.map(msg => {
        if (Array.isArray(msg.content)) {
            return {
                ...msg,
                content: msg.content.map(part => {
                    if (part.type === 'image_url' && part.image_url?.url?.startsWith('data:')) {
                        return { type: 'image_url', image_url: { url: '[IMAGE_DATA_REMOVED]' } };
                    }
                    if (part.type === 'input_audio' && typeof part.input_audio?.data === 'string' && part.input_audio.data.length > 0) {
                        return { type: 'input_audio', input_audio: { ...part.input_audio, data: '[AUDIO_DATA_REMOVED]' } };
                    }
                    return part;
                })
            };
        }
        return msg;
    });
}

function saveConversationHistory() {
    try {
        const sanitized = sanitizeHistoryForStorage(conversationHistory);
        sessionStorage.setItem('broke_chat_history', JSON.stringify(sanitized));
    } catch (e) {
        console.warn('[STORAGE] Failed to save history:', e.message);
    }
}

function sanitizeHistoryForAPI(history) {
    const lastIndex = history.length - 1;
    return history.map((msg, index) => {
        if (!Array.isArray(msg.content)) return msg;
        const isLastUserMessage = index === lastIndex && msg.role === 'user';
        const filteredParts = msg.content.filter(part => {
            if (part.type === 'image_url') {
                const url = part.image_url?.url;
                if (!url || url === '[IMAGE_DATA_REMOVED]') return false;
            }
            if (part.type === 'input_audio') {
                if (!isLastUserMessage) return false;
                const data = part.input_audio?.data;
                if (!data || data === '[AUDIO_DATA_REMOVED]') return false;
            }
            return true;
        });
        return { ...msg, content: filteredParts.length > 0 ? filteredParts : '' };
    });
}

window.deleteMessage = function(messageHash) {
    if (!messageHash) return;
    if (isStreaming) {
        console.warn('[DELETE] Cannot delete messages while streaming');
        return;
    }
    if (!confirm('Delete this message? This will remove it from the conversation context.')) return;

    console.log(`[DELETE] Removing message with hash: ${messageHash}`);
    const originalLength = conversationHistory.length;
    conversationHistory = conversationHistory.filter(msg => {
        const msgHash = window.computeMessageHash ? window.computeMessageHash(msg.content) : null;
        return msgHash !== messageHash;
    });

    const removedCount = originalLength - conversationHistory.length;
    if (removedCount > 0) {
        saveConversationHistory();
    }

    const messageDiv = document.querySelector(`[data-message-hash="${messageHash}"]`);
    if (messageDiv) {
        messageDiv.style.transition = 'opacity 0.3s ease-out';
        messageDiv.style.opacity = '0';
        setTimeout(() => messageDiv.remove(), 300);
    }
};

function showStopButton() {
    document.getElementById('sendButton').style.display = 'none';
    document.getElementById('stopButton').style.display = 'block';
    isStreaming = true;
    const promptInput = document.getElementById('promptInput');
    const attachButton = document.getElementById('attachButton');
    if (promptInput) { promptInput.disabled = true; promptInput.placeholder = 'Please wait...'; }
    if (attachButton) attachButton.disabled = true;
    document.querySelectorAll('.delete-button').forEach(btn => { btn.disabled = true; btn.style.cursor = 'not-allowed'; btn.style.opacity = '0.5'; });
}

function showSendButton() {
    document.getElementById('stopButton').style.display = 'none';
    document.getElementById('sendButton').style.display = 'block';
    isStreaming = false;
    const promptInput = document.getElementById('promptInput');
    const attachButton = document.getElementById('attachButton');
    if (promptInput) { promptInput.disabled = false; promptInput.placeholder = 'Ask your question...'; }
    if (attachButton) attachButton.disabled = false;
    document.querySelectorAll('.delete-button').forEach(btn => { btn.disabled = false; btn.style.cursor = 'pointer'; btn.style.opacity = ''; });
}

window.stopInference = function() {
    if (!isStreaming) return;
    console.log('Stopping inference...');

    if (currentReader) { try { currentReader.cancel(); } catch (e) { console.warn('Failed to cancel reader:', e); } currentReader = null; }
    if (currentController) { try { currentController.abort(); } catch (e) { console.warn('Failed to abort controller:', e); } currentController = null; }

    if (currentBotMessage) {
        const assistantContent = currentBotMessage.getAttribute('data-content') || '';
        if (assistantContent.trim()) {
            conversationHistory.push({ role: 'assistant', content: assistantContent + '\n\n[Generation stopped by user]', model: currentBotMessage.getAttribute('data-model') || 'unknown' });
            saveConversationHistory();
        }
        const responseTime = Date.now() - (sessionStartTime || Date.now());
        const model = currentBotMessage.getAttribute('data-model') || 'unknown';
        window.finalizeBotMessage(currentBotMessage, model, responseTime, null, null);
        window.enableBulkDownloadButtons(currentBotMessage);
        currentBotMessage = null;
    }
    showSendButton();
    window.updateConnectionStatus(true, 'Generation stopped by user');
    window.hideTypingIndicator();
};

// Main send message function
window.sendMessage = async function() {
    if (isStreaming) {
        console.warn('[SEND] Blocked: Cannot send message while streaming');
        return;
    }

    const input = document.getElementById('promptInput');
    const chatArea = document.getElementById('chatArea');
    const sendButton = document.getElementById('sendButton');
    const mainModelSelect = document.getElementById('mainModelSelect');

    let prompt = input.value.trim();

    const filesMetadata = window.getAttachedFilesMetadata();
    const filesContent = window.getAttachedFilesContent();
    if (filesContent) prompt += filesContent;

    const images = window.getAttachedImagesForAPI();
    const audios = window.getAttachedAudioForAPI();

    if (!prompt && window.getAttachedFilesCount() === 0) return;

    let messageContent;
    if (images.length > 0 || audios.length > 0) {
        messageContent = [ { type: 'text', text: prompt } ];
        messageContent.push(...images);
        messageContent.push(...audios);
    } else {
        messageContent = prompt;
    }

    conversationHistory.push({ role: 'user', content: messageContent });
    saveConversationHistory();
    window.addMessage(prompt, MESSAGE_TYPE.USER, null, filesMetadata.length > 0 ? filesMetadata : null);
    input.value = '';

    sendButton.disabled = true;
    showStopButton();
    sessionStartTime = Date.now();
    window.updateConnectionStatus(true, 'Processing request...');
    window.showTypingIndicator();

    let complexityScore = null;
    let routingData = null;
    try {
        routingData = await getComplexityPrediction(prompt);
        if (routingData) {
            complexityScore = routingData.complexity_score;
            const tier = window.getComplexityTier(complexityScore);
            window.updateConnectionStatus(true, `Analyzing complexity: ${tier} (${complexityScore.toFixed(2)})...`);
        }
    } catch (e) { console.warn('Complexity prediction failed:', e); }

    let manualComplexity = null;
    let manualModel = null;
    let finalComplexity = complexityScore;

    if (!serverCapabilities.hasComplexityEndpoint && serverCapabilities.hasStandardModelsEndpoint && mainModelSelect) {
        manualModel = mainModelSelect.value;
        console.log('Manual model selection required, selected:', manualModel);
        if (!manualModel) {
            window.updateConnectionStatus(false, 'Please select a model');
            sendButton.disabled = false;
            showSendButton();
            input.disabled = false;
            return;
        }
        window.updateConnectionStatus(true, `Using model: ${manualModel.replace('mlx-community/', '')}...`);
    } else if (debugMode === 'manual') {
        const complexitySlider = document.getElementById('complexitySlider');
        const modelSelect = document.getElementById('modelSelect');
        if (modelSelect && modelSelect.value !== 'auto') {
            manualModel = modelSelect.value;
            window.updateConnectionStatus(true, `Manual model: ${manualModel} (direct selection)...`);
        } else if (complexitySlider) {
            manualComplexity = parseFloat(complexitySlider.value);
            finalComplexity = manualComplexity;
            window.updateConnectionStatus(true, `Manual complexity: ${window.getComplexityTier(finalComplexity)} (${finalComplexity.toFixed(2)})...`);
        }
    } else {
        if (finalComplexity !== null && finalComplexity !== undefined) {
            window.updateConnectionStatus(true, `Auto complexity: ${window.getComplexityTier(finalComplexity)} (${finalComplexity.toFixed(2)})...`);
        } else {
            window.updateConnectionStatus(true, 'Processing request...');
        }
    }

    try {
        const audioFile = window.getAttachedAudioFile();
        const selectedModel = manualModel || mainModelSelect?.value || 'auto';
        const MAX_AUDIO_SIZE_CHAT = 5 * 1024 * 1024;

        if (audioFile && audios.length > 0 && images.length === 0) {
            const strategy = window.getAudioEndpointStrategy(selectedModel);
            console.log(`[AUDIO] Strategy for model ${selectedModel}: ${strategy}`);

            if (strategy === 'chat' && audioFile.size > MAX_AUDIO_SIZE_CHAT) {
                const sizeMB = (audioFile.size / (1024 * 1024)).toFixed(1);
                window.showWarning(`Audio file too large for chat model (${sizeMB}MB > 5MB limit). Use a transcription model like Whisper for larger files.`);
                window.updateConnectionStatus(false, 'Audio too large for chat model');
                showSendButton();
                sendButton.disabled = false;
                input.disabled = false;
                window.hideTypingIndicator();
                return;
            }

            if (strategy === 'transcriptions' || strategy === 'try_transcriptions_first') {
                window.updateConnectionStatus(true, 'Transcribing audio...');
                try {
                    const result = await transcribeAudio(audioFile, selectedModel);
                    if (result && result.text) {
                        const transcriptionText = result.text;
                        console.log('[AUDIO] Transcription successful:', transcriptionText.substring(0, 100) + '...');
                        conversationHistory.push({ role: 'assistant', content: transcriptionText, model: selectedModel });
                        conversationHistory = sanitizeHistoryForStorage(conversationHistory);
                        saveConversationHistory();
                        const responseTime = Date.now() - sessionStartTime;
                        window.addMessage(transcriptionText, MESSAGE_TYPE.BOT, selectedModel);
                        window.updateConnectionStatus(true, 'Transcription complete');
                        showSendButton();
                        sendButton.disabled = false;
                        input.disabled = false;
                        window.clearAttachedFiles();
                        return;
                    }
                    if (strategy === 'try_transcriptions_first') {
                        console.log('[AUDIO] Falling back to chat/completions with input_audio');
                        if (audioFile.size > MAX_AUDIO_SIZE_CHAT) {
                            const sizeMB = (audioFile.size / (1024 * 1024)).toFixed(1);
                            throw new Error(`Audio file too large for chat (${sizeMB}MB > 5MB). Model does not support transcription.`);
                        }
                        window.updateConnectionStatus(true, 'Using chat mode for audio...');
                    }
                } catch (transcriptionError) {
                    if (strategy === 'transcriptions') throw transcriptionError;
                    console.log('[AUDIO] Transcription failed, falling back to chat:', transcriptionError.message);
                    if (audioFile.size > MAX_AUDIO_SIZE_CHAT) {
                        const sizeMB = (audioFile.size / (1024 * 1024)).toFixed(1);
                        throw new Error(`Audio file too large for chat (${sizeMB}MB > 5MB). Transcription failed: ${transcriptionError.message}`);
                    }
                    window.updateConnectionStatus(true, 'Using chat mode for audio...');
                }
            }
        }

        const apiHistory = conversationHistory.length > 0 ? sanitizeHistoryForAPI(conversationHistory) : [];
        const requestBody = {
            model: manualModel || 'auto',
            messages: apiHistory.length > 0 ? apiHistory : [ { role: 'user', content: prompt } ],
            temperature: audios.length > 0 ? 0.0 : 0.7,
            stream: true
        };

        if (finalComplexity !== complexityScore) requestBody.debug_complexity_override = finalComplexity;
        if (manualModel) requestBody.debug_model_override = manualModel;

        const response = await createChatCompletion(requestBody);
        const requestId = response.headers.get('X-Request-ID');
        if (requestId) console.log(`[API] X-Request-ID: ${requestId}`);

        currentReader = response.body.getReader();
        const decoder = new TextDecoder();
        let buffer = '';
        let currentModel = 'unknown';

        const botMessageDiv = window.createBotMessagePlaceholder();
        currentBotMessage = botMessageDiv;
        chatArea.appendChild(botMessageDiv);
        chatArea.scrollTop = chatArea.scrollHeight;

        let tokenCount = 0;
        let complexity = finalComplexity;

        while (true) {
            if (!currentReader) { console.log('[ABORT] Reader cancelled, exiting stream loop'); break; }

            const { done, value } = await currentReader.read();
            if (done) break;

            buffer += decoder.decode(value, { stream: true });
            const lines = buffer.split('\n');
            buffer = lines.pop();

            for (const line of lines) {
                if (line.startsWith('data: ')) {
                    const data = line.slice(6).trim();
                    if (data === '[DONE]') {
                        const responseTime = Date.now() - sessionStartTime;
                        const finalRequestId = 'req-' + Date.now();
                        const assistantContent = botMessageDiv.getAttribute('data-content') || '';
                        if (assistantContent.trim()) {
                            conversationHistory.push({ role: 'assistant', content: assistantContent, model: currentModel });
                            conversationHistory = sanitizeHistoryForStorage(conversationHistory);
                            saveConversationHistory();
                        }
                        window.finalizeBotMessage(botMessageDiv, currentModel, responseTime, complexity, routingData, finalRequestId);
                        window.enableBulkDownloadButtons(botMessageDiv);
                        window.updateConnectionStatus(true, `Response complete (${tokenCount} tokens)`);
                        showSendButton();
                        currentReader = null;
                        currentBotMessage = null;
                        return;
                    }

                    try {
                        const chunk = JSON.parse(data);
                        const delta = chunk.choices[0]?.delta;
                        const previousModel = currentModel;
                        currentModel = chunk.model || currentModel;

                        if (currentModel !== 'unknown' && currentModel !== previousModel) {
                            window.showTypingIndicator(currentModel);
                        }

                        if (delta?.content) {
                            if (!currentBotMessage) { console.log('[ABORT] Message aborted, stopping stream processing'); break; }

                            tokenCount += delta.content.split(/\s+/).length;
                            window.updateRawDebugView(delta.content);
                            console.log('RAW MODEL TOKEN:', JSON.stringify(delta.content));

                            window.appendToBotMessage(botMessageDiv, delta.content, currentModel, complexity);
                            chatArea.scrollTop = chatArea.scrollHeight;
                            window.updateConnectionStatus(true, `Streaming from ${currentModel}... (${tokenCount} tokens)`);

                            await new Promise(resolve => setTimeout(resolve, 20));
                        }

                        if (chunk.choices[0]?.finish_reason) {
                            const responseTime = Date.now() - sessionStartTime;
                            const finalRequestId = 'req-' + Date.now();
                            const assistantContent = botMessageDiv.getAttribute('data-content') || '';
                            if (assistantContent.trim()) {
                                conversationHistory.push({ role: 'assistant', content: assistantContent, model: currentModel });
                                conversationHistory = sanitizeHistoryForStorage(conversationHistory);
                                saveConversationHistory();
                            }

                            window.finalizeBotMessage(botMessageDiv, currentModel, responseTime, complexity, routingData, finalRequestId);
                            window.enableBulkDownloadButtons(botMessageDiv);
                            window.updateConnectionStatus(true, `Response complete (${tokenCount} tokens)`);
                            showSendButton();
                            currentReader = null;
                            currentBotMessage = null;
                            return;
                        }
                    } catch (e) {
                        console.warn('Failed to parse chunk:', data);
                    }
                }
            }
        }
    } catch (error) {
        console.error('API Error:', error);
        window.hideTypingIndicator();
        window.addMessage(`Error: ${error.message}`, MESSAGE_TYPE.BOT, 'error');
        window.updateConnectionStatus(false, 'Connection error - Is the API started?');
    } finally {
        sendButton.disabled = false;
        showSendButton();
        window.hideTypingIndicator();
        currentReader = null;
        currentBotMessage = null;
        window.clearAttachedFiles();
    }
};

window.initializeChat = async function() {
    window.restoreChatHistory();
    console.log('Starting chat initialization...');
    window.updateConnectionStatus(false, 'Testing connection...');

    try {
        console.log('Checking API health...');
        const healthData = await checkAPIHealth();
        console.log('Health data:', healthData);
        window.updateConnectionStatus(true, 'Ready');

        if (healthData.nodes) {
            const nodeCount = Object.keys(healthData.nodes).length;
            const version = healthData.version || 'unknown';
            window.updateModelInfo(`Cluster: ${nodeCount} nodes • v${version}`, null);
        } else if (healthData.service) {
            window.updateModelInfo(`${healthData.service} • localhost:3000`, null);
        } else {
            window.updateModelInfo('API: localhost:3000', null);
        }

        const routingButton = document.querySelector('button[onclick="showRoutingInfo()"]');
        if (routingButton && !serverCapabilities.hasComplexityEndpoint) routingButton.style.display = 'none';

        if (!serverCapabilities.hasComplexityEndpoint && serverCapabilities.hasStandardModelsEndpoint) {
            console.log('No automatic routing detected, checking if model selection is needed...');
            await setupModelSelector();
            const mainModelSelect = document.getElementById('mainModelSelect');
            if (mainModelSelect && lastSelectedModel) {
                const options = Array.from(mainModelSelect.options);
                const savedOption = options.find(opt => opt.value === lastSelectedModel);
                if (savedOption) {
                    mainModelSelect.value = lastSelectedModel;
                    const displayName = lastSelectedModel.replace('mlx-community/', '');
                    window.updateModelInfo(`Model: ${displayName}`, null);
                    console.log('Restored selected model:', displayName);
                }
            }
        }

        setupPeriodicHealthCheck((connected, healthData) => {
            if (connected) {
                if (!isStreaming) window.updateConnectionStatus(true, 'Ready');
            } else {
                window.updateConnectionStatus(false, 'Connection interrupted');
            }
        });
    } catch (error) {
        window.updateConnectionStatus(false, error.message);
    }

    const routingModal = document.getElementById('routingModal');
    if (routingModal) {
        routingModal.addEventListener('click', function(e) { if (e.target === this) closeRoutingModal(); });
    }
};

async function setupModelSelector() {
    console.log('Setting up model selector for non-BROKE server...');

    const modelSelectorArea = document.getElementById('modelSelectorArea');
    const mainModelSelect = document.getElementById('mainModelSelect');

    if (!modelSelectorArea || !mainModelSelect) { console.error('Model selector elements not found!'); return; }

    modelSelectorArea.style.display = 'flex';
    modelSelectorArea.style.alignItems = 'center';

    const modelData = await loadAvailableModels();
    console.log('Model data received:', modelData);

    if (!modelData || !modelData.models || modelData.models.length === 0) {
        console.error('No models available!');
        mainModelSelect.innerHTML = '<option value="">No models available</option>';
        return;
    }

    mainModelSelect.innerHTML = '';
    modelData.models.forEach((model, index) => {
        const option = document.createElement('option');
        option.value = model;
        const displayName = model.replace('mlx-community/', '');
        option.textContent = displayName;
        if (index === 0) option.selected = true;
        mainModelSelect.appendChild(option);
    });

    mainModelSelect.addEventListener('change', function() {
        const selectedModel = this.value;
        const displayName = selectedModel.replace('mlx-community/', '');
        if (conversationHistory.length > 0 && lastSelectedModel && lastSelectedModel !== selectedModel) {
            showModelSwitchModal(selectedModel, displayName);
        } else {
            lastSelectedModel = selectedModel;
            sessionStorage.setItem('broke_selected_model', selectedModel);
            window.updateModelInfo(`Model: ${displayName}`, null);
        }
    });

    if (mainModelSelect.value) {
        const initialModel = mainModelSelect.value;
        const displayName = initialModel.replace('mlx-community/', '');
        lastSelectedModel = initialModel;
        sessionStorage.setItem('broke_selected_model', initialModel);
        window.updateModelInfo(`Model: ${displayName}`, null);
        console.log('Initial model selected:', displayName);
    }
}

function showModelSwitchModal(newModel, displayName) {
    const overlay = document.createElement('div');
    overlay.className = 'modal-overlay';
    overlay.style.cssText = `position: fixed; top: 0; left: 0; width: 100%; height: 100%; background: rgba(0,0,0,0.5); display: flex; align-items: center; justify-content: center; z-index: 1000;`;
    overlay.innerHTML = `
        <div class="modal" style="background: white; padding: 30px; border-radius: 10px; box-shadow: 0 4px 20px rgba(0,0,0,0.3); max-width: 400px; text-align: center;">
            <h3>Model Switch</h3>
            <p>Switching to <strong>${displayName}</strong>.<br>Keep your chat history with the new model?</p>
            <div style="margin-top: 20px; display: flex; gap: 15px; justify-content: center;">
                <button class="modal-button primary" style="padding: 10px 20px; border: none; border-radius: 5px; cursor: pointer; font-weight: bold; min-width: 100px; background: #007AFF; color: white;">Keep History</button>
                <button class="modal-button secondary" style="padding: 10px 20px; border: none; border-radius: 5px; cursor: pointer; font-weight: bold; min-width: 100px; background: #6c757d; color: white;">Start Fresh</button>
            </div>
        </div>`;

    const buttons = overlay.querySelectorAll('.modal-button');
    buttons[0].onclick = () => { document.body.removeChild(overlay); lastSelectedModel = newModel; sessionStorage.setItem('broke_selected_model', newModel); window.updateModelInfo(`Model: ${displayName}`, null); };
    buttons[1].onclick = () => { document.body.removeChild(overlay); conversationHistory = []; saveConversationHistory(); lastSelectedModel = newModel; sessionStorage.setItem('broke_selected_model', newModel); window.updateModelInfo(`Model: ${displayName}`, null); const chatArea = document.getElementById('chatArea'); chatArea.innerHTML = `<div class="message bot-message"><strong>nChat:</strong> Hello! New conversation with ${displayName} started.</div>`; };
    buttons.forEach(button => { button.addEventListener('mouseenter', () => button.style.opacity = '0.8'); button.addEventListener('mouseleave', () => button.style.opacity = '1'); });
    document.body.appendChild(overlay);
}

window.clearChat = function() {
    const chatArea = document.getElementById('chatArea');
    const hasMessages = chatArea && chatArea.querySelectorAll('.message').length > 1;
    if (conversationHistory.length === 0 && !hasMessages) { console.log('[CLEAR] Nothing to clear'); return; }

    const overlay = document.createElement('div');
    overlay.className = 'modal-overlay';
    overlay.style.cssText = `position: fixed; top: 0; left: 0; width: 100%; height: 100%; background: rgba(0,0,0,0.5); display: flex; align-items: center; justify-content: center; z-index: 1000;`;
    overlay.innerHTML = `
        <div class="modal" style="background: white; padding: 30px; border-radius: 10px; box-shadow: 0 4px 20px rgba(0,0,0,0.3); max-width: 400px; text-align: center;">
            <h3>Clear Chat</h3>
            <p>Are you sure you want to clear the entire chat history?</p>
            <div style="margin-top: 20px; display: flex; gap: 15px; justify-content: center;">
                <button class="modal-button primary" style="padding: 10px 20px; border: none; border-radius: 5px; cursor: pointer; font-weight: bold; min-width: 100px; background: #dc3545; color: white;">Clear All</button>
                <button class="modal-button secondary" style="padding: 10px 20px; border: none; border-radius: 5px; cursor: pointer; font-weight: bold; min-width: 100px; background: #6c757d; color: white;">Cancel</button>
            </div>
        </div>`;

    const buttons = overlay.querySelectorAll('.modal-button');
    buttons[0].onclick = () => {
        document.body.removeChild(overlay);
        conversationHistory = [];
        try { sessionStorage.removeItem('broke_chat_history'); console.log('[CLEAR] Chat history cleared'); } catch (e) { console.error('[CLEAR] Failed to clear sessionStorage:', e); }
        if (window.clearAttachedFiles) window.clearAttachedFiles();
        const chatArea = document.getElementById('chatArea');
        chatArea.innerHTML = '<div class="message bot-message"><strong>nChat:</strong> Chat cleared. Ask me a new question!</div>';
        console.log('[CLEAR] Chat cleared successfully');
    };
    buttons[1].onclick = () => document.body.removeChild(overlay);
    buttons.forEach(button => { button.addEventListener('mouseenter', () => button.style.opacity = '0.8'); button.addEventListener('mouseleave', () => button.style.opacity = '1'); });
    document.body.appendChild(overlay);
};

function restoreChatHistory() {
    if (conversationHistory.length > 0) {
        console.log('Restoring chat history with', conversationHistory.length, 'messages');
        const chatArea = document.getElementById('chatArea');
        chatArea.innerHTML = '<div class="message bot-message"><strong>BROKE:</strong> Previous conversation restored.</div>';

        conversationHistory.forEach(msg => {
            if (msg.role === 'user') window.addMessage(msg.content, MESSAGE_TYPE.USER);
            else if (msg.role === 'assistant') window.addMessage(msg.content, MESSAGE_TYPE.BOT, msg.model || null);
        });

        setTimeout(() => {
            const allBotMessages = chatArea.querySelectorAll('.bot-message');
            allBotMessages.forEach(msg => window.enableBulkDownloadButtons(msg));
        }, 200);
    }
}

window.addEventListener('load', () => { setTimeout(restoreChatHistory, 100); });
