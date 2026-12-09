// Project Structure Detection and Bulk Download
// Central entry point - loads and wires all bulk download modules
//
// Module load order (via index.html <script> tags):
//   1. markdown/constants.js, lexer.js, confidence.js, fallback.js, parser.js
//   2. chat/tree-detection.js
//   3. chat/file-system.js
//   4. chat/bulk-download.js
//   5. chat/bulk-ui.js
//   6. chat/project-structure.js (this file)

const requiredModules = {
    'tree-detection.js': ['isProjectStructure','parseProjectStructure','generateSyntheticProjectStructure'],
    'file-system.js': ['getProjectRootHandle','ensureProjectRootHandle','saveFileToProject'],
    'bulk-download.js': ['bulkDownloadToProject','restoreBulkDownloadState','getBulkStateForMessage'],
    'bulk-ui.js': ['showStructureReviewModal','closeStructureReviewModal','confirmStructureDownload']
};

let missingModules = [];
for (const [moduleName, exports] of Object.entries(requiredModules)) {
    for (const exportName of exports) {
        if (typeof window[exportName] !== 'function') missingModules.push(`${moduleName} → window.${exportName}`);
    }
}

if (missingModules.length > 0) {
    console.error('[PROJECT-STRUCTURE] Missing module exports:', missingModules);
    console.error('[PROJECT-STRUCTURE] Ensure modules loaded in order: markdown constants/lexer/confidence/fallback/parser → tree-detection → file-system → bulk-download → bulk-ui → project-structure');
}

console.log('[PROJECT-STRUCTURE] Module system initialized');
