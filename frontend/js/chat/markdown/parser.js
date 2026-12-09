// Markdown Parser

function toFileResult(pathInfo) {
    if (!pathInfo) return null;
    const fullPath = pathInfo.normalized || pathInfo.value || pathInfo.raw || pathInfo || '';
    const basename = pathInfo.basename || (typeof fullPath === 'string' ? fullPath.split('/').pop() : '');
    if (!basename) return null;
    return { basename, fullPath };
}

function validateExtensionWhitelist(candidate) {
    const hasExtension = !!candidate.extension;
    const isKnownExt = hasExtension && window.KNOWN_EXTENSIONS.includes(candidate.extension.toLowerCase());
    const isKnownFilename = window.HIGH_CONFIDENCE_FILENAMES.some(known => known.toLowerCase() === candidate.basename.toLowerCase());
    const isDotfile = candidate.basename && candidate.basename.startsWith('.');
    const startsWithKnownBasename = window.KNOWN_BASENAMES_WITHOUT_EXT.some(known => candidate.basename.toLowerCase().startsWith(known.toLowerCase()));
    return isKnownExt || isKnownFilename || isDotfile || startsWithKnownBasename;
}

window.shouldAcceptCandidate = function(candidate, blockLanguage, expectedFilenames = []) {
    if (!candidate) return false;

    const context = { afterTermFile: !!candidate.afterTermFile, inHeading: candidate.source === 'heading', inList: candidate.source === 'list', expectedFilenames: expectedFilenames };

    if (candidate.source === 'meta' || candidate.source === 'paren' || candidate.source === 'inline') return validateExtensionWhitelist(candidate);
    if (candidate.source === 'emphasis') return validateExtensionWhitelist(candidate);

    const confidence = window.evaluateConfidence({ value: candidate.fullPath, extension: candidate.extension, hasColon: candidate.hasColon }, context);
    if (confidence === 'HIGH' || confidence === 'MEDIUM') return validateExtensionWhitelist(candidate);
    return window.extensionMatchesLanguage(candidate.extension, blockLanguage);
};

window.resolveFilenameForBlock = function(blockToken, context, expectedFilenames = []) {
    const candidates = [];
    const blockLanguage = blockToken.language || 'text';

    if (blockToken.pathInfo || blockToken.pathHint) {
        const pathInfo = blockToken.pathInfo || window.normalizePath(blockToken.pathHint);
        if (pathInfo && pathInfo.basename) candidates.push({ source: 'meta', fullPath: pathInfo.normalized, basename: pathInfo.basename, extension: pathInfo.extension });
    }

    if (context.paren) {
        const parenInfo = window.normalizePath(context.paren.value || context.paren);
        const headingValue = context.heading ? (context.heading.headingValue || context.heading.value) : null;
        const listValue = context.list ? context.list.value : null;
        const matchesHeading = headingValue && parenInfo && window.pathEndsWith(parenInfo.normalized, headingValue);
        const matchesList = listValue && parenInfo && window.pathEndsWith(parenInfo.normalized, listValue);
        if (parenInfo && (matchesHeading || matchesList)) candidates.push({ source: 'paren', fullPath: parenInfo.normalized, basename: parenInfo.basename, extension: parenInfo.extension });
    }

    if (blockToken.inlinePathInfo) candidates.push({ source: 'inline', fullPath: blockToken.inlinePathInfo.value || blockToken.inlinePathInfo.normalized, basename: blockToken.inlinePathInfo.basename, extension: blockToken.inlinePathInfo.extension });

    if (context.heading) { const headingInfo = window.normalizePath(context.heading.value); if (headingInfo && headingInfo.basename) candidates.push({ source: 'heading', fullPath: headingInfo.normalized, basename: headingInfo.basename, extension: headingInfo.extension || context.heading.extension }); }
    else if (context.list) { const listInfo = window.normalizePath(context.list.value); if (listInfo && listInfo.basename) candidates.push({ source: 'list', fullPath: listInfo.normalized, basename: listInfo.basename, extension: listInfo.extension || context.list.extension, hasColon: context.list.hasColon }); }

    if (context.keyword) { const keywordInfo = window.normalizePath(context.keyword.value); if (keywordInfo && keywordInfo.basename) candidates.push({ source: 'keyword', fullPath: keywordInfo.normalized, basename: keywordInfo.basename, extension: keywordInfo.extension || context.keyword.extension, hasColon: context.keyword.hasColon, afterTermFile: context.keyword.afterTermFile }); }

    for (const candidate of candidates) { if (window.shouldAcceptCandidate(candidate, blockLanguage, expectedFilenames)) return toFileResult({ normalized: candidate.fullPath, basename: candidate.basename }); }

    return null;
};

window.parseFilenameTokens = function(text, expectedFilenames = []) {
    const tokens = window.tokenize(text);
    const filenameArray = [];
    let context = { heading: null, list: null, keyword: null, paren: null };

    for (const token of tokens) {
        if (token.type === 'TERM_HEADING_FILENAME') { context.heading = token; context.list = null; context.keyword = null; }
        else if (token.type === 'LIST_FILENAME') { context.list = token; context.heading = null; context.keyword = null; }
        else if (token.type === 'PAREN_PATH') { context.paren = token; }
        else if (token.type === 'TERM_FILE') { context.keyword = null; }
        else if (token.type === 'TOK_FILENAME') { context.keyword = token; }
        else if (token.type === 'TERM_BLOCKSTART') {
            const fileInfo = window.resolveFilenameForBlock(token, context, expectedFilenames);
            filenameArray.push(fileInfo);
            context = { heading: null, list: null, keyword: null, paren: null };
        }
    }

    filenameArray.forEach(item => {
        if (!item || !item.fullPath) return;
        if (item.fullPath.includes(':')) return;
        const withoutLeadingSlash = item.fullPath.replace(/^\/+/, '');
        const segments = withoutLeadingSlash.split('/').filter(Boolean);
        if (segments.length < 2) return;
        const first = segments[0]; const second = segments[1];
        if (first && first === second && window.KNOWN_TOP_LEVEL_DIRS && window.KNOWN_TOP_LEVEL_DIRS.has(first)) {
            item.fullPath = [first, ...segments.slice(2)].join('/');
            item.basename = item.fullPath.split('/').pop();
        }
    });

    const hasRootLevelFiles = filenameArray.some(item => item && item.fullPath && !item.fullPath.includes('/'));
    const pathsWithDirs = filenameArray.filter(item => item && item.fullPath && item.fullPath.includes('/'));

    if (pathsWithDirs.length > 0) {
        const firstSegments = pathsWithDirs.map(item => item.fullPath.replace(/^\//, '').split('/')[0]);
        const candidateRoot = firstSegments[0];
        const allShareRoot = firstSegments.every(seg => seg === candidateRoot);

        if (allShareRoot && !candidateRoot.includes(':')) {
            if (window.KNOWN_TOP_LEVEL_DIRS && window.KNOWN_TOP_LEVEL_DIRS.has(candidateRoot)) return filenameArray;
            if (hasRootLevelFiles) return filenameArray;

            const secondLevelDirs = new Set();
            const hasDeepPaths = pathsWithDirs.some(item => item.fullPath.replace(/^\//,'').split('/').length > 2);
            pathsWithDirs.forEach(item => { const parts = item.fullPath.replace(/^\//,'').split('/'); if (parts.length > 2) secondLevelDirs.add(parts[1]); });
            const hasStructuralDiversity = secondLevelDirs.size >= 2 || hasDeepPaths;

            if (hasStructuralDiversity) {
                filenameArray.forEach(item => {
                    if (item && item.fullPath) {
                        const withoutLeadingSlash = item.fullPath.replace(/^\//, '');
                        if (withoutLeadingSlash.startsWith(candidateRoot + '/')) { const stripped = withoutLeadingSlash.substring(candidateRoot.length + 1); item.fullPath = stripped; item.basename = stripped.split('/').pop(); }
                    }
                });
            }
        }
    }

    return filenameArray;
};

window.parseCodeBlockWithComment = function(codeContent, blockLanguage, projectRoots = []) {
    return window.detectFilenameFromCode(codeContent, blockLanguage, projectRoots);
};
