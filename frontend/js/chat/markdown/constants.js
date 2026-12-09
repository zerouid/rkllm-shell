// Markdown Parser Constants

window.KNOWN_EXTENSIONS = ['js','jsx','ts','tsx','py','java','go','rs','php','rb','swift','kt','c','cpp','h','hpp','cs','html','css','scss','json','yaml','yml','toml','xml','sql','sh','bash','md','txt','r','scala','perl','lua','dart','vue','conf','config','ini','properties','cfg','svg','png','jpg','jpeg','gif','webp','ico','bmp','woff','woff2','ttf','otf','eot','mp3','mp4','webm','ogg','wav','pdf'];

window.getExtensionPattern = function() {
    return '(' + window.KNOWN_EXTENSIONS.join('|') + ')';
};

window.KNOWN_BASENAMES_WITHOUT_EXT = ['Cargo','Makefile','Dockerfile','Rakefile','Gemfile','Procfile','Vagrantfile'];

window.HIGH_CONFIDENCE_FILENAMES = ['Cargo.toml','Cargo.lock','package.json','package-lock.json','tsconfig.json','webpack.config.js','vite.config.js','vite.config.ts','next.config.js','nuxt.config.js','setup.py','requirements.txt','pyproject.toml','setup.cfg','Gemfile','Gemfile.lock','Rakefile','go.mod','go.sum','Dockerfile','docker-compose.yml','docker-compose.yaml','.dockerignore','.gitignore','.gitattributes','.env','Makefile','CMakeLists.txt','.editorconfig','.prettierrc','eslint.config.js','.eslintrc.json','.eslintrc.js'];

window.EXTENSION_TO_LANGUAGE = {
    'js':['javascript','js','node'],'jsx':['javascript','jsx','react'],'ts':['typescript','ts'],'tsx':['typescript','tsx','react'],
    'py':['python','py'],'java':['java'],'go':['go','golang'],'rs':['rust','rs'],'php':['php'],'rb':['ruby','rb'],
    'swift':['swift'],'kt':['kotlin','kt'],'c':['c'],'cpp':['cpp','c++','cxx'],'h':['c','cpp','c++'],'hpp':['cpp','c++'],
    'cs':['csharp','cs','c#'],'html':['html','htm'],'css':['css'],'scss':['scss','sass'],'json':['json'],
    'yaml':['yaml','yml'],'yml':['yaml','yml'],'toml':['toml'],'xml':['xml'],'sql':['sql'],'sh':['bash','sh','shell'],
    'bash':['bash','sh','shell'],'md':['markdown','md'],'txt':['text','txt','plain'],'r':['r'],'scala':['scala'],
    'perl':['perl','pl'],'lua':['lua'],'dart':['dart'],'vue':['vue'],'ini':['ini','dosini']
};

window.detectLanguageFromPath = function(filepath) {
    if (!filepath) return 'text';
    const parts = filepath.split('/');
    const filename = parts[parts.length - 1];
    if (filename.startsWith('.') && !filename.includes('.', 1)) return 'text';
    const lastDot = filename.lastIndexOf('.');
    if (lastDot === -1 || lastDot === 0) return 'text';
    const ext = filename.substring(lastDot + 1).toLowerCase();
    const languages = window.EXTENSION_TO_LANGUAGE[ext];
    return languages ? languages[0] : 'text';
};

window.pathEndsWith = function(fullPath, tail) {
    if (!fullPath || !tail) return false;
    const normalize = (value) => value.replace(/\\/g, '/').toLowerCase();
    return normalize(fullPath).endsWith(normalize(tail));
};

window.normalizePath = function(rawPath) {
    if (!rawPath || typeof rawPath !== 'string') return null;
    let raw = rawPath.trim().replace(/^["'`]/, '').replace(/["'`]$/, '');
    const isWindowsDrive = /^[A-Za-z]:/.test(raw);
    let normalized = raw.replace(/\\\\/g, '\\').replace(/\\/g, '/').replace(/^\.\/+/, '').replace(/\/{2,}/g, '/');
    if (normalized.length > 1 && normalized.endsWith('/')) normalized = normalized.slice(0, -1);
    if (isWindowsDrive) normalized = normalized.replace(/^([A-Za-z]):\/?/, '$1:/');
    const isAbsolute = normalized.startsWith('/') || isWindowsDrive;
    const hasRoot = normalized.startsWith('/');
    const parts = normalized.split('/');
    const basename = parts[parts.length - 1] || '';
    const isKnownBasename = window.KNOWN_BASENAMES_WITHOUT_EXT.some(known => known.toLowerCase() === basename.toLowerCase());
    let extension = '';
    if (!isKnownBasename) {
        const lastDot = basename.lastIndexOf('.');
        if (lastDot > 0 && lastDot < basename.length - 1) extension = basename.slice(lastDot + 1);
    }
    return { raw, normalized, basename, extension, isAbsolute, isWindowsDrive, hasRoot };
};

window.stripToRelativePath = function(pathInfo) {
    if (!pathInfo || (!pathInfo.hasRoot && !pathInfo.isWindowsDrive)) return pathInfo;
    const rel = pathInfo.normalized.replace(/^[A-Za-z]:\/?/, '').replace(/^\/+/, '');
    const segments = rel.split('/').filter(Boolean);
    const firstSegment = segments[0] || '';
    if (window.KNOWN_TOP_LEVEL_DIRS && window.KNOWN_TOP_LEVEL_DIRS.has(firstSegment)) return window.normalizePath(rel);
    else if (segments.length > 1) return window.normalizePath(segments.slice(1).join('/'));
    return window.normalizePath(rel);
};
