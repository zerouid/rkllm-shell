// Fallback Filename Detection

window.detectFilenameFromCode = function(codeContent, blockLanguage, projectRoots = []) {
    if (!codeContent) return null;

    const firstLine = codeContent.split('\n')[0].trim();

    // Pattern 1: Explicit "filename:" or "file:" keyword
    const explicitPattern = /^(?:#|\/\/|<!--|\/\*)\s*(?:filename|file)\s*:\s*([\w\-\.\/]+\.\w+)/i;
    let match = firstLine.match(explicitPattern);
    if (match) {
        let fullPath = match[1];
        if (fullPath.startsWith('/')) {
            const withoutLeadingSlash = fullPath.replace(/^\/+/, '');
            const segments = withoutLeadingSlash.split('/').filter(Boolean);
            const firstSegment = segments[0] || '';
            if (window.KNOWN_TOP_LEVEL_DIRS && window.KNOWN_TOP_LEVEL_DIRS.has(firstSegment)) fullPath = withoutLeadingSlash;
            else if (segments.length > 1) fullPath = segments.slice(1).join('/');
            else fullPath = withoutLeadingSlash;
        }
        for (const rootName of projectRoots) { if (fullPath.startsWith(rootName + '/')) { fullPath = fullPath.substring(rootName.length + 1); break; } }
        return { basename: fullPath.split('/').pop(), fullPath: fullPath };
    }

    // Pattern 2a: DOTFILES in comments
    const dotfilePathPatterns = [
        /^#\s+((?:[\w\-]+\/)*(\.\w[\w\-]*))\s*$/,
        /^\/\/\s+((?:[\w\-]+\/)*(\.\w[\w\-]*))\s*$/,
        /^<!--\s+((?:[\w\-]+\/)*(\.\w[\w\-]*))\s*-->$/,
        /^\/\*\s+((?:[\w\-]+\/)*(\.\w[\w\-]*))\s*\*\/$/
    ];

    for (const pattern of dotfilePathPatterns) {
        match = firstLine.match(pattern);
        if (match) {
            let fullPath = match[1];
            if (fullPath.startsWith('/')) {
                const withoutLeadingSlash = fullPath.replace(/^\/+/, '');
                const segments = withoutLeadingSlash.split('/').filter(Boolean);
                const firstSegment = segments[0] || '';
                if (window.KNOWN_TOP_LEVEL_DIRS && window.KNOWN_TOP_LEVEL_DIRS.has(firstSegment)) fullPath = withoutLeadingSlash;
                else if (segments.length > 1) fullPath = segments.slice(1).join('/');
                else fullPath = withoutLeadingSlash;
            }
            for (const rootName of projectRoots) { if (fullPath.startsWith(rootName + '/')) { fullPath = fullPath.substring(rootName.length + 1); break; } }
            return { basename: fullPath.split('/').pop(), fullPath: fullPath };
        }
    }

    // Pattern 2b: Direct path in comment
    const directPathPatterns = [
        /^#\s+([\w\-\.\/]+\.(\w+))\s*$/,
        /^\/\/\s+([\w\-\.\/]+\.(\w+))\s*$/,
        /^<!--\s+([\w\-\.\/]+\.(\w+))\s*-->$/,
        /^\/\*\s+([\w\-\.\/]+\.(\w+))\s*\*\/$/
    ];

    for (const pattern of directPathPatterns) {
        match = firstLine.match(pattern);
        if (match) {
            let fullPath = match[1];
            const extension = match[2];
            if (window.KNOWN_EXTENSIONS.includes(extension.toLowerCase())) {
                if (fullPath.startsWith('/')) {
                    const withoutLeadingSlash = fullPath.replace(/^\/+/, '');
                    const segments = withoutLeadingSlash.split('/').filter(Boolean);
                    const firstSegment = segments[0] || '';
                    if (window.KNOWN_TOP_LEVEL_DIRS && window.KNOWN_TOP_LEVEL_DIRS.has(firstSegment)) fullPath = withoutLeadingSlash;
                    else if (segments.length > 1) fullPath = segments.slice(1).join('/');
                    else fullPath = withoutLeadingSlash;
                }
                for (const rootName of projectRoots) { if (fullPath.startsWith(rootName + '/')) { fullPath = fullPath.substring(rootName.length + 1); break; } }
                return { basename: fullPath.split('/').pop(), fullPath: fullPath };
            }
        }
    }

    // Pattern 3: Filename without extension + derive from language
    const noExtPattern = /^(?:#|\/\/|<!--|\/\*)\s+([\w\-]+)\s*(?:-->|\*\/)?\s*$/;
    match = firstLine.match(noExtPattern);
    if (match && blockLanguage) {
        const baseName = match[1];
        const isKnownBasename = window.KNOWN_BASENAMES_WITHOUT_EXT.some(known => known.toLowerCase() === baseName.toLowerCase());
        if (isKnownBasename) {
            const extension = Object.keys(window.EXTENSION_TO_LANGUAGE).find(ext => window.EXTENSION_TO_LANGUAGE[ext].includes(blockLanguage.toLowerCase()));
            if (extension) {
                const filename = `${baseName}.${extension}`;
                return { basename: filename, fullPath: filename };
            }
        }
    }

    return null;
};
