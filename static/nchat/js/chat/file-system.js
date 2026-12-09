// File System Access API Wrapper

let projectRootHandle = null;

window.getProjectRootHandle = function() { return projectRootHandle; };

window.ensureProjectRootHandle = async function(forceNew = false) {
    if (forceNew) projectRootHandle = null;
    const isValid = await verifyProjectRoot();
    if (!projectRootHandle || !isValid) {
        if (!isValid && projectRootHandle) { console.log('Existing project root lost or inaccessible, requesting new selection'); projectRootHandle = null; }
        const selected = await selectProjectRoot();
        if (!selected) return null;
    }
    return projectRootHandle;
};

async function selectProjectRoot() {
    try {
        if (!('showDirectoryPicker' in window)) { alert('Your browser does not support directory selection. Please use Chrome or Edge.'); return false; }
        projectRootHandle = await window.showDirectoryPicker({ mode: 'readwrite', startIn: 'documents' });
        console.log('Project root selected:', projectRootHandle.name);
        return true;
    } catch (error) { if (error.name === 'AbortError') console.log('User cancelled directory selection'); else console.error('Error selecting directory:', error); return false; }
}

async function createDirectoryPath(rootHandle, pathString) {
    if (!pathString) return rootHandle;
    const parts = pathString.split('/').filter(p => p);
    let currentHandle = rootHandle;
    for (const part of parts) { try { currentHandle = await currentHandle.getDirectoryHandle(part, { create: true }); } catch (error) { console.error(`Failed to create directory: ${part}`, error); throw error; } }
    return currentHandle;
}

window.saveFileToProject = async function saveFileToProject(rootHandle, filePath, fileName, content) {
    console.log(`[SAVE] Starting save - rootHandle:`, rootHandle, 'path:', filePath, 'file:', fileName);
    try {
        const dirHandle = await createDirectoryPath(rootHandle, filePath);
        const fileHandle = await dirHandle.getFileHandle(fileName, { create: true });
        const writable = await fileHandle.createWritable();
        await writable.write(content);
        await writable.close();
        console.log(`[SAVE] ✓ Successfully saved: ${filePath}/${fileName}`);
        return { success: true };
    } catch (error) {
        console.error(`[SAVE] ✗ Failed to save ${filePath}/${fileName}:`, error);
        return { success: false, error };
    }
};

async function verifyProjectRoot() {
    if (!projectRootHandle) return false;
    try {
        const permission = await projectRootHandle.queryPermission({ mode: 'readwrite' });
        if (permission !== 'granted') return false;
        return true;
    } catch (error) { console.warn('Project root verification failed:', error); return false; }
}

window.__fileSystem = { getHandle: () => projectRootHandle, setHandle: (handle) => { projectRootHandle = handle; }, selectRoot: selectProjectRoot, verifyRoot: verifyProjectRoot };
