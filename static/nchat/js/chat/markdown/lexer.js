// Markdown Lexer (Tokenizer)

window.scanBlockRanges = function(text) {
    const blockRanges = [];
    const lines = text.split('\n');
    let linePos = 0;
    let inBlock = false;
    let blockStart = -1;
    let fenceLen = 0;
    const FENCE = /^(\s{0,3})(`{3,})(.*)$/;

    for (let i = 0; i < lines.length; i++) {
        const line = lines[i];
        const m = FENCE.exec(line);
        if (m) {
            const ticks = m[2].length;
            const rest = m[3];
            const isPure = /^\s*$/.test(rest);
            const infoHasBacktick = rest.indexOf('`') !== -1;
            if (!inBlock) {
                if (!infoHasBacktick) { inBlock = true; fenceLen = ticks; blockStart = linePos + line.length + 1; }
            } else if (ticks >= fenceLen && isPure) {
                blockRanges.push({ start: blockStart, end: linePos + line.length });
                inBlock = false; blockStart = -1; fenceLen = 0;
            } else if (ticks >= fenceLen && !infoHasBacktick) {
                blockRanges.push({ start: blockStart, end: linePos });
                blockStart = linePos + line.length + 1; fenceLen = ticks;
            }
        }
        linePos += line.length + 1;
    }
    if (inBlock && blockStart !== -1) blockRanges.push({ start: blockStart, end: text.length });
    return blockRanges;
};

function extractInlinePathFromBlock(blockText) {
    if (!blockText) return null;
    const hasDotfileBody = (basename) => { if (!basename || !basename.startsWith('.')) return true; const body = basename.replace(/^\.+/, ''); return body.length > 0 && /[A-Za-z0-9]/.test(body); };
    const lines = blockText.split('\n');

    for (const line of lines) {
        const trimmed = line.trim();
        if (!trimmed) continue;
        const explicit = trimmed.match(/^(?:#|\/\/|<!--|\/\*|--)\s*(?:filename|file)\s*:\s*([^\s]+(?: [^\s]+)*)/i);
        if (explicit) {
            let pathInfo = window.normalizePath(explicit[1]);
            pathInfo = window.stripToRelativePath(pathInfo);
            if (pathInfo && pathInfo.basename) return { value: pathInfo.normalized, basename: pathInfo.basename, extension: pathInfo.extension, source: 'inline' };
        }
        const direct = trimmed.match(/^(?:#|\/\/|<!--|\/\*|--)\s*([/\\]?[\w .\-\\/]+(?:\.[\w]+)?)/);
        if (direct) {
            let rawPath = direct[1].replace(/(-->|\/\*)$/, '').trim().replace(/\s+--$/, '').replace(/\s+—$/, '').replace(/[:\-]+\s*$/, '');
            let pathInfo = window.normalizePath(rawPath);
            pathInfo = window.stripToRelativePath(pathInfo);
            if (pathInfo && pathInfo.basename) {
                const isKnownBasename = window.KNOWN_BASENAMES_WITHOUT_EXT.some(known => known.toLowerCase() === pathInfo.basename.toLowerCase());
                const isDotfile = pathInfo.basename.startsWith('.');
                if (isDotfile && !hasDotfileBody(pathInfo.basename)) continue;
                if (pathInfo.extension || isKnownBasename || isDotfile) return { value: pathInfo.normalized, basename: pathInfo.basename, extension: pathInfo.extension, source: 'inline' };
            }
        }
        break;
    }
    return null;
}

window.tokenize = function(text) {
    const tokens = [];
    let pos = 0;
    let blockIndex = 0;
    let expectFilename = false;
    const blockRanges = window.scanBlockRanges(text);

    function isInsideCodeBlock(position) { return blockRanges.some(range => position >= range.start && position <= range.end); }

    const tokensToScan = ['TERM_HEADING_FILENAME','LIST_FILENAME','PAREN_PATH','TOK_FILENAME','TERM_FILE','TERM_BLOCKSTART'];

    while (pos < text.length) {
        let matched = false;
        const inCodeBlock = isInsideCodeBlock(pos);

        for (const tokenType of tokensToScan) {
            const patterns = window.TOKEN_PATTERNS[tokenType];
            if (!patterns) continue;
            if (inCodeBlock) continue;

            for (const patternDef of patterns) {
                const regex = new RegExp(patternDef.regex.source, patternDef.regex.flags);
                regex.lastIndex = pos;
                const match = regex.exec(text.substring(pos));

                if (match && match.index === 0) {
                    const extracted = patternDef.extract ? patternDef.extract(match) : {};
                    if (patternDef.extract && extracted === null) continue;

                    const token = { type: tokenType };
                    if (patternDef.extract && extracted) Object.assign(token, extracted);

                    if (tokenType === 'TOK_FILENAME') {
                        const hasExtension = !!token.extension;
                        const isKnownExt = hasExtension && window.KNOWN_EXTENSIONS.includes(token.extension.toLowerCase());
                        const isKnownBasename = window.KNOWN_BASENAMES_WITHOUT_EXT.some(known => known.toLowerCase() === token.basename.toLowerCase());
                        const startsWithKnownBasename = window.KNOWN_BASENAMES_WITHOUT_EXT.some(known => token.basename.toLowerCase().startsWith(known.toLowerCase()));
                        const isDotfile = token.basename && token.basename.startsWith('.');
                        if (hasExtension && !isKnownExt && !isKnownBasename && !startsWithKnownBasename && !isDotfile) { pos += patternDef.length(match); matched = true; expectFilename = false; break; }
                        if (isDotfile) { const body = token.basename.replace(/^\.+/,''); if (body.length === 0 || !/[A-Za-z0-9]/.test(body)) { pos += patternDef.length(match); matched = true; expectFilename = false; break; } }
                        const requiresTermFile = !!patternDef.requiresTermFile || !!token.requiresTermFile;
                        const allowStandalone = !!patternDef.allowStandalone;
                        if (!expectFilename && !token.hasColon && !allowStandalone) { pos += patternDef.length(match); matched = true; break; }
                    }

                    if (tokenType === 'TERM_BLOCKSTART') token.blockIndex = blockIndex++;
                    if (tokenType === 'TERM_FILE') expectFilename = true;
                    else if (tokenType === 'TOK_FILENAME') { token.afterTermFile = expectFilename; expectFilename = false; }
                    else if (tokenType === 'TERM_BLOCKSTART') expectFilename = false;

                    tokens.push(token);
                    pos += patternDef.length(match);
                    matched = true;
                    break;
                }
            }
            if (matched) break;
        }

        if (!matched) {
            pos++;
            if (expectFilename && text[pos - 1] === '\n') {
                const nextChars = text.substring(pos, pos + 50);
                if (!/^[\s]*[\w\-\.\/`]+\.\w+/.test(nextChars)) expectFilename = false;
            }
        }
    }

    tokens.forEach((token) => {
        if (token.type === 'TERM_BLOCKSTART') {
            const range = blockRanges[token.blockIndex];
            if (!range) return;
            const blockText = text.substring(range.start, range.end);
            const inlinePath = extractInlinePathFromBlock(blockText);
            if (inlinePath) { token.inlinePath = inlinePath.value; token.inlinePathInfo = inlinePath; }
        }
    });

    return tokens;
};
