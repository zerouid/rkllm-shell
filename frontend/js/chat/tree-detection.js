// Tree Structure Detection and Parsing

window.sanitizeMojibake = function(s) {
    if (!s || s.indexOf('�') === -1) return s;
    return s.replace(/�+/g, '└');
};

window.isProjectStructure = function(codeContent) {
    if (!codeContent) return false;
    const lines = codeContent.split('\n');
    if (lines.length < 3) return false;
    const treePattern = /[├└│─�]|[+\\|`]-+/;
    const treeLines = lines.filter(line => treePattern.test(line));
    const filePattern = /\.(rs|js|jsx|ts|tsx|py|java|go|toml|json|yaml|yml|md|txt|html|css|xml)$/i;
    const directoryPattern = /\/$/;
    const structureLines = lines.filter(line => filePattern.test(line) || directoryPattern.test(line));
    const hasTreeSymbols = (treeLines.length / lines.length) >= 0.5;
    const firstLineIsRoot = lines.length > 0 && (lines[0].endsWith('/') || lines[0].match(/^[\w\-\.]+\/$/));
    const hasFileStructure = structureLines.length >= 5 && firstLineIsRoot;
    return hasTreeSymbols || hasFileStructure;
};

function connectorColumn(line) {
    let col = -1;
    const uni = line.search(/[├└�]/);
    if (uni >= 0) col = uni;
    const ascii = line.search(/[+\\|`]-+/);
    if (ascii >= 0 && (col === -1 || ascii < col)) col = ascii;
    return col;
}

window.parseProjectStructure = function(codeContent) {
    const lines = codeContent.split('\n').filter(l => l.trim());
    const files = [];
    let rootName = 'project';
    let currentPath = [];
    let colStack = [];

    let startIndex = 1;
    let hasExplicitRoot = true;

    if (lines.length > 0) {
        const firstLine = lines[0];
        if (/^[├└│─�]|^[+\\|`]-+/.test(firstLine)) { rootName = 'project'; startIndex = 0; hasExplicitRoot = false; }
        else { rootName = firstLine.replace(/\/$/, '').trim(); startIndex = 1; hasExplicitRoot = true; }
    }

    for (let i = startIndex; i < lines.length; i++) {
        const line = lines[i];
        let cleaned = line.replace(/^[├└│─�\s+\\|`]+/, '').replace(/^-+\s*/, '').trim();
        cleaned = cleaned.replace(/\s*(#|\/\/).*$/, '').trim();
        cleaned = cleaned.replace(/\s*\([^()]*\)\s*$/, '').trim();
        if (!cleaned) continue;

        let isDirectory = cleaned.endsWith('/');
        let name = cleaned.replace(/\/$/, '');
        name = name.replace(/\s*[\(\[\{](folder|file|dir|directory)[\)\]\}]\s*$/i, '').trim();

        if (!isDirectory && !/\./.test(name)) {
            const knownFilesWithoutExt = ['Dockerfile','Makefile','Rakefile','Gemfile','Procfile','LICENSE','README'];
            isDirectory = !knownFilesWithoutExt.includes(name);
        }

        let col = connectorColumn(line);
        if (col < 0) { const firstNonSpace = line.search(/\S/); col = firstNonSpace < 0 ? 0 : firstNonSpace; }

        while (colStack.length > 0 && colStack[colStack.length - 1] > col) colStack.pop();

        let depth;
        if (colStack.length > 0 && colStack[colStack.length - 1] === col) depth = colStack.length - 1;
        else { depth = colStack.length; colStack.push(col); }

        currentPath = currentPath.slice(0, depth);
        currentPath.push(name);

        if (!isDirectory) {
            files.push({ path: currentPath.slice(0, -1).join('/'), name: name, fullPath: currentPath.join('/') });
            currentPath.pop();
        }
    }

    return { rootName, files };
};

window.generateSyntheticProjectStructure = function(messageElement) {
    if (!messageElement) return null;

    const codeBlocks = messageElement.querySelectorAll('.code-download-btn[data-fullpath]');

    let filesWithPaths = [];
    const filesWithoutPaths = [];

    for (const btn of codeBlocks) {
        const fullPath = btn.getAttribute('data-fullpath');
        const filename = btn.getAttribute('data-filename');
        const language = btn.getAttribute('data-language');
        const isStructure = btn.getAttribute('data-is-structure') === 'true';

        if (!filename) continue;
        if (isStructure) { console.log('[SYNTHETIC] Skipping tree structure block:', filename); continue; }
        if (language === 'bash' || language === 'tree') {
            const container = btn.closest('.code-block-container');
            if (container && container.nextElementSibling?.classList.contains('bulk-download-container')) { console.log('[SYNTHETIC] Skipping project tree block:', filename); continue; }
        }

        if (fullPath && fullPath.trim()) {
            const lastSlash = fullPath.lastIndexOf('/');
            if (lastSlash >= 0) { filesWithPaths.push({ path: fullPath.substring(0, lastSlash), name: fullPath.substring(lastSlash + 1), fullPath: fullPath }); }
            else { filesWithPaths.push({ path: '', name: fullPath, fullPath: fullPath }); }
        } else { filesWithoutPaths.push({ path: '', name: filename, fullPath: filename }); }
    }

    if (filesWithPaths.length < 2) return null;

    function shouldStripRoot(commonRoot, filesWithPaths) {
        if (window.KNOWN_TOP_LEVEL_DIRS && window.KNOWN_TOP_LEVEL_DIRS.has(commonRoot)) { console.log('[SYNTHETIC] Root is known top-level directory:', commonRoot, '→ NOT stripping'); return false; }
        const secondLevelDirs = new Set();
        filesWithPaths.forEach(f => { const parts = f.fullPath.split('/'); if (parts.length >= 2 && parts[0] === commonRoot) secondLevelDirs.add(parts[1]); });
        if (secondLevelDirs.size < 2) { console.log('[SYNTHETIC] No structural diversity under root:', commonRoot, `(${secondLevelDirs.size} second-level dir) → NOT stripping`); return false; }
        console.log('[SYNTHETIC] Root meets all criteria for stripping:', commonRoot, `(${secondLevelDirs.size} second-level dirs)`);
        return true;
    }

    let hasDuplicatePrefixPattern = false;
    if (filesWithPaths.length >= 2) {
        const pathsWithMultipleSegments = filesWithPaths.filter(f => f.fullPath.split('/').length >= 2);
        if (pathsWithMultipleSegments.length >= 2) hasDuplicatePrefixPattern = pathsWithMultipleSegments.every(f => { const segments = f.fullPath.split('/'); return segments[0] === segments[1]; });
    }

    let rootName = 'project';
    const rootDirs = filesWithPaths.map(f => f.fullPath.split('/')[0]).filter(d => d);

    if (rootDirs.length > 0) {
        const counts = {};
        rootDirs.forEach(dir => { counts[dir] = (counts[dir] || 0) + 1; });
        const maxCount = Math.max(...Object.values(counts));
        if (maxCount === filesWithPaths.length) {
            const commonRoot = Object.keys(counts).find(k => counts[k] === maxCount);
            if (commonRoot) {
                const prefix = commonRoot + '/';
                const allStartWithRoot = filesWithPaths.every(f => f.fullPath.startsWith(prefix));
                if (allStartWithRoot) {
                    const shouldStrip = hasDuplicatePrefixPattern || shouldStripRoot(commonRoot, filesWithPaths);
                    if (shouldStrip) {
                        if (hasDuplicatePrefixPattern) console.log('[SYNTHETIC] Duplicate prefix detected:', commonRoot + '/' + commonRoot, '→ Stripping first segment');
                        rootName = commonRoot;
                        filesWithPaths = filesWithPaths.map(f => ({ ...f, path: f.path.startsWith(prefix) ? f.path.substring(prefix.length) : f.path, fullPath: f.fullPath.substring(prefix.length) }));
                        console.log('[SYNTHETIC] Stripped root prefix from', filesWithPaths.length, 'file paths');

                        for (const btn of codeBlocks) {
                            const originalPath = btn.getAttribute('data-fullpath');
                            if (originalPath && originalPath.startsWith(prefix)) {
                                const strippedPath = originalPath.substring(prefix.length);
                                btn.setAttribute('data-fullpath', strippedPath);
                                const currentText = btn.textContent || '';
                                if (currentText.includes(originalPath)) btn.textContent = currentText.replace(originalPath, strippedPath);
                                console.log('[SYNTHETIC] Updated button:', originalPath, '→', strippedPath);
                            }
                        }
                    } else { console.log('[SYNTHETIC] Keeping root in paths:', commonRoot); rootName = 'project'; }
                } else console.log('[SYNTHETIC] Detected root not universal, using "project"');
            }
        } else console.log('[SYNTHETIC] No universal root detected (max coverage:', Math.round(maxCount / filesWithPaths.length * 100) + '%), using "project"');
    }

    const combinedFiles = [...filesWithPaths, ...filesWithoutPaths];
    const dedupedByPath = new Map();
    for (const file of combinedFiles) dedupedByPath.set(file.fullPath, file);
    const allFiles = Array.from(dedupedByPath.values());

    return { rootName: rootName, files: allFiles, synthetic: true };
};
