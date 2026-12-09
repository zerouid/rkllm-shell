// Bulk Download Orchestration and State Management

const BULK_STATE_KEY = 'broke_bulk_download_state';

const SESSION_ROOT_ENABLED = true;
const SESSION_ROOT_KEY = '__sessionRoot';

function getMessageHashFromDiv(messageDiv) {
    if (!messageDiv) return null;
    const attrHash = messageDiv.getAttribute('data-message-hash');
    if (attrHash) return attrHash;
    const rawContent = messageDiv.getAttribute('data-content') || messageDiv.textContent || '';
    return window.computeMessageHash ? window.computeMessageHash(rawContent) : null;
}

function persistBulkState(messageHash, payload) {
    if (!messageHash || !payload) return;
    try {
        const prev = JSON.parse(sessionStorage.getItem(BULK_STATE_KEY) || '{}');
        const allState = { [messageHash]: { ...payload } };
        if (prev[SESSION_ROOT_KEY]) allState[SESSION_ROOT_KEY] = prev[SESSION_ROOT_KEY];
        sessionStorage.setItem(BULK_STATE_KEY, JSON.stringify(allState));
        console.log(`[BULK-DOWNLOAD] State persisted for message ${messageHash.substring(0, 8)}...`);
    } catch (err) { console.error('[BULK-DOWNLOAD] Failed to persist state:', err); }
}

function getPersistedBulkState(messageHash) {
    if (!messageHash) return null;
    try { return JSON.parse(sessionStorage.getItem(BULK_STATE_KEY) || '{}')[messageHash] || null; } catch (err) { console.error('[BULK-DOWNLOAD] Failed to load state:', err); return null; }
}

function getCanonicalRoot() {
    if (!SESSION_ROOT_ENABLED) return null;
    try { const all = JSON.parse(sessionStorage.getItem(BULK_STATE_KEY) || '{}'); return all[SESSION_ROOT_KEY] || null; } catch (_) { return null; }
}

function establishCanonicalRoot(name) {
    if (!SESSION_ROOT_ENABLED || !name) return getCanonicalRoot();
    try {
        const all = JSON.parse(sessionStorage.getItem(BULK_STATE_KEY) || '{}');
        if (!all[SESSION_ROOT_KEY]) { all[SESSION_ROOT_KEY] = name; sessionStorage.setItem(BULK_STATE_KEY, JSON.stringify(all)); console.log(`[BULK-DOWNLOAD] Session-canonical root established: "${name}" (interim)`); }
        return all[SESSION_ROOT_KEY];
    } catch (_) { return getCanonicalRoot(); }
}

window.getCanonicalRoot = getCanonicalRoot;
window.establishCanonicalRoot = establishCanonicalRoot;

window.getBulkStateForMessage = function(messageDiv) {
    if (!messageDiv) return null;
    const messageHash = getMessageHashFromDiv(messageDiv);
    if (!messageHash) return null;
    return getPersistedBulkState(messageHash);
};

window.restoreBulkDownloadState = function(messageDiv) {
    const messageHash = getMessageHashFromDiv(messageDiv);
    if (!messageHash) return;
    const saved = getPersistedBulkState(messageHash);
    if (!saved || !saved.structure) return;

    if (saved.structure && !saved.structure.rootHandleName) saved.structure.rootHandleName = saved.rootHandleName || 'project_root';

    const buttons = messageDiv.querySelectorAll('.bulk-download-btn');
    buttons.forEach(btn => {
        try { btn.setAttribute('data-structure', JSON.stringify(saved.structure)); } catch (err) { console.warn('Failed to attach persisted structure to button:', err); }
        btn.setAttribute('data-view-only', 'true');
        if (saved.rootHandleName) btn.setAttribute('data-root-name', saved.rootHandleName);
        if (saved.conflictStrategy) btn.setAttribute('data-conflict-strategy', saved.conflictStrategy);
        if (saved.conflicts) btn.setAttribute('data-conflicts', JSON.stringify(saved.conflicts));
        if (saved.failedCount && saved.failedCount > 0) {
            btn.innerHTML = '⚠️ View project tree';
            btn.title = 'Some files failed; view project tree';
            const infoText = btn.parentElement?.querySelector('.bulk-download-info');
            if (infoText) infoText.textContent = 'Download finished; some files failed. View tree.';
        } else {
            btn.innerHTML = '👁 View project tree';
            btn.title = 'View project tree';
            const infoText = btn.parentElement?.querySelector('.bulk-download-info');
            if (infoText) infoText.textContent = 'Files downloaded. View tree.';
        }
        btn.disabled = false;
        btn.classList.add('downloaded');
    });
};

window.bulkDownloadToProject = async function(buttonElement, event) {
    const messageDiv = buttonElement.closest('.bot-message');
    if (!messageDiv) { alert('Error: Could not find message container'); return; }

    const structureData = buttonElement.getAttribute('data-structure');
    if (!structureData) { alert('Error: No project structure data found'); return; }

    const structure = JSON.parse(structureData);
    const conflictsData = buttonElement.getAttribute('data-conflicts');
    const conflicts = conflictsData ? JSON.parse(conflictsData) : null;

    const forceNewDownload = event && event.shiftKey;

    if (forceNewDownload) {
        const fileSystem = window.__fileSystem;
        if (fileSystem) fileSystem.setHandle(null);
        if (structure.rootHandleName) { delete structure.rootHandleName; try { buttonElement.setAttribute('data-structure', JSON.stringify(structure)); } catch (err) { console.warn('[BULK-DOWNLOAD] Failed to update structure:', err); } }
        try { sessionStorage.removeItem(BULK_STATE_KEY); console.log('[BULK-DOWNLOAD] Shift+Click: Cleared entire session store'); } catch (err) { console.error('[BULK-DOWNLOAD] Failed to clear session store:', err); }
    }

    const isViewOnly = buttonElement.getAttribute('data-view-only') === 'true';
    if (isViewOnly && !forceNewDownload) { if (window.showStructureReviewModal) window.showStructureReviewModal(structure, null, conflicts, { viewOnly: true, conflictStrategy: buttonElement.getAttribute('data-conflict-strategy') }); return; }

    if (isViewOnly && forceNewDownload) {
        buttonElement.removeAttribute('data-view-only'); buttonElement.removeAttribute('data-root-name');
        buttonElement.removeAttribute('data-conflict-strategy'); buttonElement.removeAttribute('data-duplicate-prefix-mode');
        buttonElement.removeAttribute('data-conflicts'); buttonElement.classList.remove('downloaded');
        buttonElement.innerHTML = '📦 View Structure'; buttonElement.title = 'Click to review project structure before downloading';
        const infoText = buttonElement.parentElement?.querySelector('.bulk-download-info');
        if (infoText && structure.files) infoText.textContent = `(${structure.files.length} files detected)`;
    }

    if (window.showStructureReviewModal) {
        window.showStructureReviewModal(structure, async (editedStructure, metadata) => {
            metadata.conflicts = conflicts;
            await performBulkDownload(buttonElement, editedStructure, event, metadata);
        }, conflicts);
        return;
    }

    await performBulkDownload(buttonElement, structure, event);
};

async function performBulkDownload(buttonElement, structure, event, metadata = {}) {
    const messageDiv = buttonElement.closest('.bot-message');
    if (!messageDiv) { alert('Error: Could not find message container'); return; }

    try { buttonElement.setAttribute('data-structure', JSON.stringify(structure)); } catch (err) { console.warn('Failed to persist structure on button:', err); }

    const forceNewDirectory = event && event.shiftKey;
    const fileSystem = window.__fileSystem;
    let projectRootHandle = null;

    if (forceNewDirectory) { fileSystem.setHandle(null); const selected = await fileSystem.selectRoot(); if (!selected) return; projectRootHandle = fileSystem.getHandle(); }
    else {
        const isValid = await fileSystem.verifyRoot();
        if (!fileSystem.getHandle() || !isValid) {
            if (!isValid && fileSystem.getHandle()) { alert('⚠️ The previously selected directory no longer exists or is inaccessible.\n\nPlease select a new directory.'); fileSystem.setHandle(null); }
            const selected = await fileSystem.selectRoot();
            if (!selected) return;
        }
        projectRootHandle = fileSystem.getHandle();
    }

    const rootHandleName = projectRootHandle ? projectRootHandle.name : (buttonElement.getAttribute('data-root-name') || 'project_root');

    buttonElement.innerHTML = '⏳ Saving files...'; buttonElement.disabled = true;

    let savedCount = 0; let failedCount = 0; let aborted = false;

    const allCodeBlocks = Array.from(messageDiv.querySelectorAll('.code-download-btn'));

    for (const fileInfo of structure.files) {
        let downloadBtn = allCodeBlocks.findLast(btn => btn.getAttribute('data-fullpath') === fileInfo.fullPath);
        if (!downloadBtn) downloadBtn = allCodeBlocks.findLast(btn => btn.getAttribute('data-filename') === fileInfo.name);
        if (!downloadBtn) { console.log('[BULK] Skipping tree-only entry (no code block):', fileInfo.fullPath || fileInfo.name); continue; }

        const code = downloadBtn.getAttribute('data-code');
        if (!code) { console.log('[BULK] Skipping empty code block:', fileInfo.name); continue; }

        let pathPart = fileInfo.fullPath.includes('/') ? fileInfo.fullPath.substring(0, fileInfo.fullPath.lastIndexOf('/')) : '';
        if (structure.targetDir) pathPart = pathPart ? `${structure.targetDir}/${pathPart}` : structure.targetDir;

        console.log('[BULK] Saving:', fileInfo.fullPath, '→', pathPart, '/', fileInfo.name);
        const result = await window.saveFileToProject(projectRootHandle, pathPart, fileInfo.name, code);

        if (result.success) {
            savedCount++;
            downloadBtn.innerHTML = '✓ Saved'; downloadBtn.classList.add('downloaded');
            const displayPath = pathPart ? `${rootHandleName}/${pathPart}/${fileInfo.name}` : `${rootHandleName}/${fileInfo.name}`;
            downloadBtn.title = `Saved to ${displayPath}`;
            downloadBtn.setAttribute('data-fullpath', fileInfo.fullPath);
        } else {
            failedCount++;
            console.error('[BULK] ✗ Save failed. Total failed:', failedCount);
            if (result.error && (result.error.name === 'NotFoundError' || result.error.name === 'NotAllowedError')) {
                aborted = true;
                fileSystem.setHandle(null);
                alert(`❌ Bulk download stopped!\n\nThe project directory is no longer accessible.\nSaved ${savedCount} files before error.\n\nClick the button again to select a new directory and retry.`);
                buttonElement.innerHTML = '⚠️ Directory Lost - Click to Retry';
                buttonElement.disabled = false;
                return;
            }
        }
    }

    if (!aborted) {
        const infoText = buttonElement.parentElement?.querySelector('.bulk-download-info');
        const messageHash = getMessageHashFromDiv(messageDiv);

        const structureWithRoot = { ...structure, rootHandleName: structure.rootHandleName || rootHandleName || 'project_root' };
        buttonElement.setAttribute('data-root-name', structureWithRoot.rootHandleName || '');
        try { buttonElement.setAttribute('data-structure', JSON.stringify(structureWithRoot)); } catch (err) { console.warn('Failed to update data-structure with root info:', err); }

        if (failedCount > 0) {
            buttonElement.innerHTML = '⚠️ View project tree';
            buttonElement.title = 'Some files failed; view project tree';
            if (infoText) infoText.textContent = 'Download finished; some files failed. View tree.';
        } else {
            buttonElement.innerHTML = '👁 View project tree';
            buttonElement.title = 'View project tree';
            if (infoText) infoText.textContent = 'Files downloaded. View tree.';
        }

        buttonElement.disabled = false;
        buttonElement.setAttribute('data-view-only', 'true');
        buttonElement.classList.add('downloaded');

        if (messageHash) {
            persistBulkState(messageHash, {
                structure: structureWithRoot, failedCount,
                rootHandleName: structureWithRoot.rootHandleName || null,
                conflictStrategy: metadata.conflictStrategy || null,
                conflicts: metadata.conflicts || null,
                savedAt: Date.now()
            });
        }
    }
}
