// Confidence Evaluation Logic

window.extensionMatchesLanguage = function(extension, blockLanguage) {
    if (!extension || !blockLanguage) return false;
    const ext = extension.toLowerCase();
    const lang = blockLanguage.toLowerCase();
    const validLanguages = window.EXTENSION_TO_LANGUAGE[ext] || [];
    return validLanguages.includes(lang);
};

window.evaluateConfidence = function(token, context = {}) {
    const { afterTermFile = false, inHeading = false, inList = false, expectedFilenames = [] } = context;
    const basename = token.value.split('/').pop();

    if (afterTermFile) return 'HIGH';
    if (token.hasColon) return 'HIGH';
    if (window.HIGH_CONFIDENCE_FILENAMES.includes(basename)) return 'HIGH';

    const isInStructure = expectedFilenames.some(expected => expected === token.value || expected.endsWith('/' + token.value));
    if (isInStructure) return 'HIGH';

    if (inHeading || inList) return 'MEDIUM';

    return 'LOW';
};

window.verifyFilename = function(token, blockLanguage, context = {}) {
    const confidence = window.evaluateConfidence(token, context);
    if (confidence === 'HIGH') return true;

    if (confidence === 'MEDIUM') {
        const hasExtension = !!token.extension;
        const isKnownExt = hasExtension && window.KNOWN_EXTENSIONS.includes(token.extension.toLowerCase());
        const isKnownFilename = window.HIGH_CONFIDENCE_FILENAMES.some(known => known.toLowerCase() === token.value.split('/').pop().toLowerCase());
        return isKnownExt || isKnownFilename;
    }

    return window.extensionMatchesLanguage(token.extension, blockLanguage);
};
