// UI rendering and interaction module

const MESSAGE_TYPE = { USER: 'user', BOT: 'bot' };

window.computeMessageHash = function(content = '') {
    let hash = 0;
    let str = '';
    if (Array.isArray(content)) {
        const textPart = content.find(p => p.type === 'text');
        str = textPart?.text || '';
    } else {
        str = content || '';
    }
    for (let i = 0; i < str.length; i++) {
        hash = ((hash << 5) - hash) + str.charCodeAt(i);
        hash |= 0;
    }
    return `m${Math.abs(hash)}`;
};

window.updateConnectionStatus = function(connected, message = '') {
    const dot = document.getElementById('connectionDot');
    const statusText = document.getElementById('statusText');
    if (connected) {
        dot.classList.remove('offline');
        statusText.textContent = message || 'Connected';
    } else {
        dot.classList.add('offline');
        statusText.textContent = message || 'Disconnected';
    }
};

window.showWarning = function(message, duration = 5000) {
    let container = document.getElementById('warningToastContainer');
    if (!container) {
        container = document.createElement('div');
        container.id = 'warningToastContainer';
        container.className = 'warning-toast-container';
        document.body.appendChild(container);
    }
    const toast = document.createElement('div');
    toast.className = 'warning-toast';
    toast.innerHTML = `<span class="warning-icon">⚠️</span><span class="warning-message">${message}</span><button class="warning-close" onclick="this.parentElement.remove()">×</button>`;
    container.appendChild(toast);
    setTimeout(() => { if (toast.parentElement) { toast.classList.add('fade-out'); setTimeout(() => toast.remove(), 300); } }, duration);
};

window.updateModelInfo = function(model = '', complexity = null, responseTime = null) {
    console.log('Model info:', model, complexity, responseTime);
};

window.getComplexityTier = function(complexity) {
    if (complexity < 0.4) return 'Fast';
    if (complexity < 0.85) return 'Balanced';
    return 'Premium';
};

window.showTypingIndicator = function(model = '') {
    const dot = document.getElementById('connectionDot');
    const spinner = document.getElementById('statusSpinner');
    const statusText = document.getElementById('statusText');
    if (dot) dot.style.display = 'none';
    if (spinner) spinner.style.display = 'block';
    const modelName = model || 'Model';
    statusText.textContent = `${modelName} working...`;
};

window.hideTypingIndicator = function() {
    const dot = document.getElementById('connectionDot');
    const spinner = document.getElementById('statusSpinner');
    if (spinner) spinner.style.display = 'none';
    if (dot) dot.style.display = 'block';
};

window.updateRawDebugView = function(content) {
    window.rawOutputBuffer += content;
    const rawContent = document.getElementById('rawContent');
    rawContent.textContent = window.rawOutputBuffer;
};

window.renderFileAttachments = function(files) {
    return files.map((file, index) => {
        const fileId = `file-${Date.now()}-${index}`;
        const sizeFormatted = window.formatFileSize(file.size);
        if (file.type === 'image') {
            const dimensions = file.width && file.height ? `${file.width}×${file.height}` : '';
            return `<div class="file-attachment-chip image-attachment-chip"><div class="file-chip-header image-chip-header" onclick="toggleFileContent('${fileId}')"><img src="${file.thumbnail}" alt="${escapeHtmlForChat(file.name)}" class="file-chip-thumbnail"><div class="file-chip-info"><span class="file-chip-name">${escapeHtmlForChat(file.name)}</span><span class="file-chip-size">${dimensions} · ${sizeFormatted}</span></div><span class="file-chip-toggle" id="${fileId}-toggle">▼</span></div><div class="file-chip-content image-chip-content" id="${fileId}" style="display: none;"><img src="${file.thumbnail}" alt="${escapeHtmlForChat(file.name)}" class="image-preview-large"></div></div>`;
        } else if (file.type === 'audio') {
            const duration = file.durationLabel ? ` · ${file.durationLabel}` : '';
            return `<div class="file-attachment-chip audio-attachment-chip"><div class="file-chip-header audio-chip-header"><span class="file-chip-icon">🎧</span><span class="file-chip-name">${escapeHtmlForChat(file.name)}</span><span class="file-chip-size">${sizeFormatted}${duration}</span></div></div>`;
        } else {
            return `<div class="file-attachment-chip"><div class="file-chip-header" onclick="toggleFileContent('${fileId}')"><span class="file-chip-icon">📄</span><span class="file-chip-name">${escapeHtmlForChat(file.name)}</span><span class="file-chip-size">(${sizeFormatted})</span><span class="file-chip-toggle" id="${fileId}-toggle">▼</span></div><div class="file-chip-content" id="${fileId}" style="display: none;"><pre><code class="language-${file.language}">${escapeHtmlForChat(file.content)}</code></pre></div></div>`;
        }
    }).join('');
};

window.toggleFileContent = function(fileId) {
    const contentDiv = document.getElementById(fileId);
    const toggleIcon = document.getElementById(fileId + '-toggle');
    if (contentDiv.style.display === 'none') { contentDiv.style.display = 'block'; toggleIcon.textContent = '▲'; } else { contentDiv.style.display = 'none'; toggleIcon.textContent = '▼'; }
};

function formatFileSize(bytes) {
    if (bytes < 1024) return bytes + ' B';
    if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB';
    return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
}

function escapeHtmlForChat(text) {
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
}

window.addMessage = function(content, type, model = null, files = null) {
    const chatArea = document.getElementById('chatArea');
    const messageDiv = document.createElement('div');
    messageDiv.className = `message ${type}-message`;
    const messageHash = window.computeMessageHash ? window.computeMessageHash(content) : '';
    if (messageHash) messageDiv.setAttribute('data-message-hash', messageHash);

    if (type === 'user') {
        let rawContent = content;
        if (Array.isArray(content)) {
            const textPart = content.find(p => p.type === 'text');
            rawContent = textPart?.text || '';
        }
        const textContent = files && files.length > 0 ? rawContent.split('\n\n---\n**Attached Files:**')[0].trim() : rawContent;
        messageDiv.innerHTML = `<strong>You:</strong> ${escapeHtmlForChat(textContent)} <button class="copy-button" title="Copy to clipboard">📋</button> <button class="delete-button" title="Delete this message">🗑️</button>`;

        if (files && files.length > 0) {
            const filesContainer = document.createElement('div');
            filesContainer.className = 'message-files';
            filesContainer.innerHTML = window.renderFileAttachments(files);
            messageDiv.insertBefore(filesContainer, messageDiv.querySelector('.copy-button'));
        }

        const copyButton = messageDiv.querySelector('.copy-button');
        copyButton.addEventListener('click', () => copyToClipboard(rawContent, copyButton));

        const deleteButton = messageDiv.querySelector('.delete-button');
        deleteButton.addEventListener('click', () => { const messageHash = messageDiv.getAttribute('data-message-hash'); if (messageHash && window.deleteMessage) window.deleteMessage(messageHash); });

        const metadataDiv = document.createElement('div');
        metadataDiv.className = 'message-metadata';
        metadataDiv.innerHTML = `<span>${new Date().toLocaleTimeString('en-US')}</span>`;
        messageDiv.appendChild(metadataDiv);
    } else {
        const modelInfo = model && model !== 'error' ? ` (${model})` : '';
        const renderedContent = window.renderMarkdown(content);
        messageDiv.innerHTML = `<strong>BROKE${modelInfo}:</strong> <div class="message-content">${renderedContent} <button class="copy-button" title="Copy to clipboard">📋</button> <button class="delete-button" title="Delete this message">🗑️</button></div>`;

        const copyButton = messageDiv.querySelector('.copy-button');
        copyButton.addEventListener('click', () => copyToClipboard(content, copyButton));

        const deleteButton = messageDiv.querySelector('.delete-button');
        deleteButton.addEventListener('click', () => { const messageHash = messageDiv.getAttribute('data-message-hash'); if (messageHash && window.deleteMessage) window.deleteMessage(messageHash); });

        const metadataDiv = document.createElement('div');
        metadataDiv.className = 'message-metadata';
        metadataDiv.innerHTML = `<span>${new Date().toLocaleTimeString('en-US')}</span>`;
        messageDiv.appendChild(metadataDiv);
    }

    chatArea.appendChild(messageDiv);
    chatArea.scrollTop = chatArea.scrollHeight;
};

async function copyToClipboard(text, buttonElement) {
    try { await navigator.clipboard.writeText(text); } catch (err) { const textarea = document.createElement('textarea'); textarea.value = text; document.body.appendChild(textarea); textarea.select(); document.execCommand('copy'); document.body.removeChild(textarea); }
    const originalText = buttonElement.textContent;
    buttonElement.textContent = '✓'; buttonElement.classList.add('copied');
    setTimeout(() => { buttonElement.textContent = originalText; buttonElement.classList.remove('copied'); }, 2000);
}

window.createBotMessagePlaceholder = function() {
    const messageDiv = document.createElement('div');
    messageDiv.className = 'message bot-message';
    messageDiv.innerHTML = '<strong>BROKE:</strong> <div class="message-content"></div>';
    messageDiv.setAttribute('data-content', '');
    return messageDiv;
};

window.appendToBotMessage = function(messageDiv, content, model, complexity = null) {
    let currentContent = messageDiv.getAttribute('data-content') || '';
    currentContent += content;
    messageDiv.setAttribute('data-content', currentContent);
    const contentDiv = messageDiv.querySelector('.message-content');
    const renderedContent = window.renderMarkdown(currentContent);
    const modelInfo = model && model !== 'unknown' ? ` (${model})` : '';
    const complexityInfo = complexity !== null ? ` ${window.getComplexityTier(complexity)}` : '';
    messageDiv.querySelector('strong').textContent = `BROKE${modelInfo}${complexityInfo}:`;
    contentDiv.innerHTML = renderedContent;
};

window.finalizeBotMessage = function(messageDiv, model, responseTime, complexity = null, routingData = null, requestId = null) {
    const contentDiv = messageDiv.querySelector('.message-content');
    const rawContent = messageDiv.getAttribute('data-content') || '';
    if (!messageDiv.getAttribute('data-message-hash') && window.computeMessageHash) messageDiv.setAttribute('data-message-hash', window.computeMessageHash(rawContent));

    const existingCopyBtn = contentDiv.querySelector('.copy-button');
    const existingDeleteBtn = contentDiv.querySelector('.delete-button');
    if (existingCopyBtn) existingCopyBtn.remove();
    if (existingDeleteBtn) existingDeleteBtn.remove();

    const copyButton = document.createElement('button');
    copyButton.className = 'copy-button';
    copyButton.textContent = '📋';
    copyButton.setAttribute('title', 'Copy to clipboard');
    copyButton.addEventListener('click', () => copyToClipboard(rawContent, copyButton));
    contentDiv.appendChild(copyButton);

    const deleteButton = document.createElement('button');
    deleteButton.className = 'delete-button';
    deleteButton.textContent = '🗑️';
    deleteButton.setAttribute('title', 'Delete this message');
    deleteButton.addEventListener('click', () => { const messageHash = messageDiv.getAttribute('data-message-hash'); if (messageHash && window.deleteMessage) window.deleteMessage(messageHash); });
    contentDiv.appendChild(deleteButton);

    let metadataDiv = messageDiv.querySelector('.message-metadata');
    if (!metadataDiv) { metadataDiv = document.createElement('div'); metadataDiv.className = 'message-metadata'; messageDiv.appendChild(metadataDiv); }
    let metadataHTML = `<span>${new Date().toLocaleTimeString('en-US')}</span>`;
    if (responseTime) metadataHTML += ` • <span>${responseTime}ms</span>`;
    if (model && model !== 'unknown') metadataHTML += ` • <span>Model: ${model}</span>`;
    metadataDiv.innerHTML = metadataHTML;

    if (routingData && requestId) window.addStarRating(messageDiv, requestId, routingData);
};

window.addStarRating = function(messageDiv, requestId, routingData) {
    const existingRating = messageDiv.querySelector('.star-rating');
    if (existingRating) existingRating.remove();

    const ratingDiv = document.createElement('div');
    ratingDiv.className = 'star-rating';
    ratingDiv.innerHTML = `<span class="rating-label">Rate this response:</span> <div class="stars">` + [1,2,3,4,5].map(rating => `<span class="star" data-rating="${rating}" onclick="rateResponse('${requestId}', ${rating}, '${routingData?.selected_model || 'unknown'}')">★</span>`).join('') + `</div> <button class="routing-info-btn" onclick="showRoutingInfo(${JSON.stringify(routingData).replace(/"/g, '&quot;')})">🧠 Routing Info</button>`;
    messageDiv.appendChild(ratingDiv);
};

window.rateResponse = function(requestId, rating, model) {
    console.log(`Rating ${rating} stars for request ${requestId} (model: ${model})`);
    if (!window.userVotes) window.userVotes = new Map();
    window.userVotes.set(requestId, { rating, model, timestamp: Date.now() });
    const stars = document.querySelectorAll(`[onclick*="${requestId}"]`);
    stars.forEach((star, index) => { if (index < rating) star.classList.add('selected'); else star.classList.remove('selected'); });
    if (serverCapabilities && serverCapabilities.hasVoteEndpoint) window.submitVote(requestId, rating, model);
};

window.showRoutingInfo = function(routingData) {
    const modal = document.getElementById('routingModal');
    const details = document.getElementById('routingDetails');
    details.innerHTML = `<div class="routing-detail"><strong>Selected Model:</strong> ${routingData.selected_model || 'Unknown'}</div> <div class="routing-detail"><strong>Complexity Score:</strong> ${routingData.complexity_score?.toFixed(3) || 'N/A'}</div> <div class="routing-detail"><strong>Tier:</strong> ${window.getComplexityTier(routingData.complexity_score)}</div>`;
    modal.style.display = 'flex';
};

window.closeRoutingModal = function() { document.getElementById('routingModal').style.display = 'none'; };
