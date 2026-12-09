// Markdown Renderer with Intelligent Filename Detection

window.addDownloadButtonsToCodeBlocks = function(html, originalText) {
    const parser = new DOMParser();
    const doc = parser.parseFromString(html, 'text/html');
    const codeBlocks = doc.querySelectorAll('pre code');

    const expectedFilenames = [];
    const projectRoots = [];
    if (window.isProjectStructure && window.parseProjectStructure) {
        codeBlocks.forEach((codeElement) => {
            const codeContent = codeElement.textContent;
            if (window.isProjectStructure(codeContent)) {
                const structure = window.parseProjectStructure(codeContent);
                structure.files.forEach(file => { if (file.fullPath) expectedFilenames.push(file.fullPath); });
                if (structure.rootName && !projectRoots.includes(structure.rootName)) projectRoots.push(structure.rootName);
            }
        });
    }

    const filenameArray = window.parseFilenameTokens(originalText, expectedFilenames);

    codeBlocks.forEach((codeElement, blockIndex) => {
        const preElement = codeElement.parentElement;
        const codeContent = codeElement.textContent;

        const languageClass = Array.from(codeElement.classList).find(cls => cls.startsWith('language-'));
        const language = languageClass ? languageClass.replace('language-', '') : 'text';

        const isStructure = window.isProjectStructure && window.isProjectStructure(codeContent);

        const codeForSave = isStructure ? (window.sanitizeMojibake ? window.sanitizeMojibake(codeContent) : codeContent) : codeContent.replace(/�+/g, '');

        let detectedFilename = null;
        let detectedFullPath = null;

        if (isStructure) {
            detectedFilename = 'project.txt';
            detectedFullPath = 'project.txt';
        } else {
            if (blockIndex < filenameArray.length && filenameArray[blockIndex]) {
                const fileInfo = filenameArray[blockIndex];
                if (typeof fileInfo === 'string') detectedFilename = fileInfo;
                else if (fileInfo && fileInfo.basename) { detectedFilename = fileInfo.basename; detectedFullPath = fileInfo.fullPath; }
            }

            if (!detectedFilename) {
                const fileInfo = window.detectFilenameFromCode(codeContent, language, projectRoots);
                if (fileInfo) { detectedFilename = fileInfo.basename; detectedFullPath = fileInfo.fullPath; }
            }
        }

        if (codeContent.trim()) {
            const downloadBtn = doc.createElement('button');
            downloadBtn.className = 'code-download-btn';
            if (detectedFilename) {
                const displayName = detectedFullPath || detectedFilename;
                downloadBtn.innerHTML = `💾 ${displayName}`;
                downloadBtn.setAttribute('title', `Download ${displayName}`);
            } else {
                downloadBtn.innerHTML = '💾 Save';
                downloadBtn.setAttribute('title', 'Download code');
            }

            downloadBtn.setAttribute('data-code', codeForSave);
            downloadBtn.setAttribute('data-filename', detectedFilename || '');
            downloadBtn.setAttribute('data-fullpath', detectedFullPath || '');
            downloadBtn.setAttribute('data-language', language);
            downloadBtn.setAttribute('data-is-structure', isStructure ? 'true' : 'false');
            downloadBtn.setAttribute('onclick', `downloadCode(this, event)`);

            const clipboardBtn = doc.createElement('button');
            clipboardBtn.className = 'code-clipboard-btn';
            clipboardBtn.innerHTML = '📋';
            clipboardBtn.setAttribute('title', 'Copy to clipboard');
            clipboardBtn.setAttribute('onclick', `copyCodeToClipboard(this)`);
            clipboardBtn.setAttribute('data-code', codeForSave);

            const headerDiv = doc.createElement('div');
            headerDiv.className = 'code-block-header';
            const langLabel = doc.createElement('span');
            langLabel.className = 'code-language-label';
            langLabel.textContent = language;
            headerDiv.appendChild(langLabel);
            headerDiv.appendChild(downloadBtn);
            headerDiv.appendChild(clipboardBtn);

            const container = doc.createElement('div');
            container.className = 'code-block-container';
            preElement.parentNode.insertBefore(container, preElement);
            container.appendChild(headerDiv);
            container.appendChild(preElement);

            if (window.isProjectStructure && window.isProjectStructure(codeContent)) {
                const structure = window.parseProjectStructure(codeContent);
                const bulkDownloadDiv = doc.createElement('div');
                bulkDownloadDiv.className = 'bulk-download-container';
                const bulkBtn = doc.createElement('button');
                bulkBtn.className = 'bulk-download-btn';
                bulkBtn.innerHTML = '⏳ Waiting for response to complete...';
                bulkBtn.setAttribute('data-structure', JSON.stringify(structure));
                bulkBtn.setAttribute('onclick', 'bulkDownloadToProject(this, event)');
                bulkBtn.disabled = true;
                bulkBtn.setAttribute('data-ready-text', '📦 View Structure');
                bulkBtn.setAttribute('title', 'Click to review project structure before downloading');

                const infoText = doc.createElement('span');
                infoText.className = 'bulk-download-info';
                infoText.textContent = `(${structure.files.length} files detected)`;
                bulkDownloadDiv.appendChild(bulkBtn);
                bulkDownloadDiv.appendChild(infoText);
                container.parentNode.insertBefore(bulkDownloadDiv, container.nextSibling);
            }
        }
    });

    if (window.generateSyntheticProjectStructure) {
        const syntheticStructure = window.generateSyntheticProjectStructure(doc.body);
        const explicitTreeBtn = doc.querySelector('.bulk-download-btn');
        const hasExplicitTree = explicitTreeBtn !== null;

        if (hasExplicitTree && syntheticStructure && syntheticStructure.files.length > 0) {
            const explicitStructure = JSON.parse(explicitTreeBtn.getAttribute('data-structure'));
            const conflicts = window.detectPathConflicts(explicitStructure, syntheticStructure);
            console.log('[SYNTHETIC] Comparing tree vs code block structure');
            console.log('  Tree files:', explicitStructure.files.length);
            console.log('  Code block files:', syntheticStructure.files.length);
            console.log('  Conflicts detected:', conflicts ? conflicts.length : 0);

            if (explicitStructure.rootName && explicitStructure.rootName !== 'project') {
                syntheticStructure.rootName = explicitStructure.rootName;
                console.log('[RECONCILE] Using explicit tree rootName:', explicitStructure.rootName);
            } else if (explicitStructure.rootName === 'project' && syntheticStructure.rootName !== 'project') {
                syntheticStructure.rootName = 'project';
            }

            explicitTreeBtn.setAttribute('data-structure', JSON.stringify(syntheticStructure));
            explicitTreeBtn.setAttribute('data-synthetic', 'true');

            if (conflicts && conflicts.length > 0) {
                explicitTreeBtn.setAttribute('data-conflicts', JSON.stringify(conflicts));
                console.log('[CONFLICT] Path conflicts detected - will show in modal');
            }

            const infoText = explicitTreeBtn.nextElementSibling;
            if (infoText && infoText.classList.contains('bulk-download-info')) {
                const conflictNote = conflicts ? ` ⚠️ ${conflicts.length} conflict${conflicts.length > 1 ? 's' : ''}` : '';
                infoText.textContent = `(${syntheticStructure.files.length} files from code blocks${conflictNote})`;
            }
        } else if (!hasExplicitTree && syntheticStructure && syntheticStructure.files.length > 0) {
            const bulkDownloadDiv = doc.createElement('div');
            bulkDownloadDiv.className = 'bulk-download-container';
            bulkDownloadDiv.style.marginTop = '20px';
            bulkDownloadDiv.style.borderTop = '2px solid #e2e8f0';
            bulkDownloadDiv.style.paddingTop = '15px';

            const bulkBtn = doc.createElement('button');
            bulkBtn.className = 'bulk-download-btn';
            bulkBtn.innerHTML = '⏳ Waiting for response to complete...';
            bulkBtn.setAttribute('data-structure', JSON.stringify(syntheticStructure));
            bulkBtn.setAttribute('data-synthetic', 'true');
            bulkBtn.setAttribute('onclick', 'bulkDownloadToProject(this, event)');
            bulkBtn.disabled = true;
            bulkBtn.setAttribute('data-ready-text', '📦 Review & Download All Files');
            bulkBtn.setAttribute('title', 'Review project structure and download all files');

            const infoText = doc.createElement('span');
            infoText.className = 'bulk-download-info';
            infoText.textContent = `(${syntheticStructure.files.length} files detected from code blocks)`;

            bulkDownloadDiv.appendChild(bulkBtn);
            bulkDownloadDiv.appendChild(infoText);
            doc.body.appendChild(bulkDownloadDiv);
        }
    }

    return doc.body.innerHTML;
};

window.renderMarkdown = function(text) {
    if (!text) return '';

    marked.setOptions({ breaks: true, gfm: true, headerIds: false, mangle: false });

    try {
        const rendered = marked.parse(text);
        return window.addDownloadButtonsToCodeBlocks(rendered, text);
    } catch (error) {
        console.error('Markdown rendering error:', error);
        return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/\n/g, '<br>');
    }
};

window.downloadCode = async function(buttonElement, event) {
    const code = buttonElement.getAttribute('data-code');
    const suggestedFilename = buttonElement.getAttribute('data-filename');
    const fullPath = buttonElement.getAttribute('data-fullpath');
    const language = buttonElement.getAttribute('data-language');

    if (!code) { console.error('No code content found'); return; }

    const extensionMap = { 'python': 'py', 'javascript': 'js', 'typescript': 'ts', 'java': 'java', 'cpp': 'cpp', 'c': 'c', 'csharp': 'cs', 'go': 'go', 'rust': 'rs', 'php': 'php', 'ruby': 'rb', 'swift': 'swift', 'kotlin': 'kt', 'html': 'html', 'css': 'css', 'json': 'json', 'yaml': 'yaml', 'yml': 'yml', 'toml': 'toml', 'xml': 'xml', 'sql': 'sql', 'bash': 'sh', 'shell': 'sh', 'markdown': 'md', 'text': 'txt' };
    const extension = extensionMap[language] || 'txt';
    let filename = suggestedFilename || `download.${extension}`;

    try {
        const forceNewRoot = event && event.shiftKey;
        let projectRoot = null;

        if (window.ensureProjectRootHandle) projectRoot = await window.ensureProjectRootHandle(forceNewRoot);
        else if (window.getProjectRootHandle) projectRoot = window.getProjectRootHandle();

        const messageDiv = buttonElement.closest('.bot-message');

        if (forceNewRoot && messageDiv) {
            const allButtons = messageDiv.querySelectorAll('.code-download-btn[data-custom-path]');
            allButtons.forEach(btn => btn.removeAttribute('data-custom-path'));

            const bulkButton = messageDiv.querySelector('.bulk-download-btn[data-view-only="true"]');
            if (bulkButton) {
                bulkButton.removeAttribute('data-view-only');
                bulkButton.classList.remove('downloaded');
                bulkButton.innerHTML = '📥 Download Files';
                bulkButton.title = 'Download all files';
                bulkButton.disabled = false;
            }

            try { sessionStorage.removeItem('broke_bulk_download_state'); } catch (err) { console.warn('[DOWNLOAD] Failed to clear File-State-API:', err); }
        }

        let targetPath = fullPath || filename;
        if (forceNewRoot && projectRoot) {
            const dirPart = (fullPath && fullPath.includes('/')) ? fullPath.substring(0, fullPath.lastIndexOf('/')) : '';
            const subPath = prompt('Save to subdirectory (optional):', dirPart);
            if (subPath === null) return;
            if (subPath.trim()) targetPath = subPath.trim() + '/' + filename;
            else targetPath = filename;
        }

        const bulkState = window.getBulkStateForMessage ? window.getBulkStateForMessage(messageDiv) : null;
        const rootNameFromState = bulkState?.structure?.rootName || bulkState?.structure?.rootHandleName || null;

        const effectiveRoot = (window.establishCanonicalRoot && rootNameFromState) ? window.establishCanonicalRoot(rootNameFromState) : ((window.getCanonicalRoot ? window.getCanonicalRoot() : null) || rootNameFromState);

        if (event && event.altKey) {
            const originalPath = fullPath || filename;
            const edited = prompt('Relative path under project root:', originalPath);
            if (edited && edited.trim()) targetPath = edited.trim();
            else if (edited === null) targetPath = originalPath;
            buttonElement.setAttribute('data-custom-path', targetPath);
        } else if (buttonElement.getAttribute('data-custom-path')) {
            targetPath = buttonElement.getAttribute('data-custom-path');
        } else {
            if (effectiveRoot && targetPath) {
                const normalized = targetPath.replace(/^\/+/, '');
                if (normalized.startsWith(effectiveRoot + '/')) targetPath = normalized.substring(effectiveRoot.length + 1);
                else if (normalized === effectiveRoot) targetPath = filename;
            }
        }

        if (projectRoot && targetPath) {
            const pathParts = targetPath.split('/');
            const fileName = pathParts[pathParts.length - 1];
            const dirPath = pathParts.slice(0, -1).join('/');
            const rootName = projectRoot.name || 'project_root';
            const displayPath = dirPath ? `${rootName}/${dirPath}/${fileName}` : `${rootName}/${fileName}`;
            buttonElement.title = `Save to ${displayPath}`;

            console.log(`[DOWNLOAD] Saving to project: ${dirPath}/${fileName}`);
            const result = await window.saveFileToProject(projectRoot, dirPath, fileName, code);

            if (!result.success) throw result.error || new Error('Failed to save to project');
            console.log('[DOWNLOAD] ✓ Saved to project directory');
        } else if ('showSaveFilePicker' in window) {
            const isDotfile = filename.startsWith('.');
            const options = { suggestedName: filename };
            if (!isDotfile) options.types = [{ description: 'Text Files', accept: { 'text/plain': ['.' + extension] } }];

            const fileHandle = await window.showSaveFilePicker(options);
            const writable = await fileHandle.createWritable();
            await writable.write(code);
            await writable.close();
            console.log('[DOWNLOAD] File saved via Save-As dialog');
        } else {
            const blob = new Blob([code], { type: 'text/plain;charset=utf-8' });
            const url = URL.createObjectURL(blob);
            const a = document.createElement('a');
            a.href = url; a.download = filename;
            document.body.appendChild(a); a.click(); document.body.removeChild(a);
            URL.revokeObjectURL(url);
            console.log('[DOWNLOAD] File downloaded via fallback (Downloads folder)');
        }

        const originalText = buttonElement.innerHTML;
        buttonElement.innerHTML = '✓ Saved'; buttonElement.classList.add('downloaded');
        setTimeout(() => { buttonElement.innerHTML = originalText; buttonElement.classList.remove('downloaded'); }, 2000);

    } catch (error) {
        if (error.name === 'AbortError') { console.log('[DOWNLOAD] User cancelled save dialog'); }
        else { console.error('[DOWNLOAD] Error saving file:', error); alert('Failed to save file: ' + error.message); }
    }
};

window.copyCodeToClipboard = async function(buttonElement) {
    const code = buttonElement.getAttribute('data-code');
    if (!code) { console.error('No code content found'); return; }

    try { await navigator.clipboard.writeText(code); } catch (error) {
        try { const textarea = document.createElement('textarea'); textarea.value = code; textarea.style.position = 'fixed'; textarea.style.opacity = '0'; document.body.appendChild(textarea); textarea.select(); document.execCommand('copy'); document.body.removeChild(textarea); } catch (fallbackError) { console.error('Fallback copy failed:', fallbackError); alert('Failed to copy code to clipboard'); return; }
    }
    const originalText = buttonElement.innerHTML;
    buttonElement.innerHTML = '✓';
    setTimeout(() => { buttonElement.innerHTML = originalText; }, 2000);
};
