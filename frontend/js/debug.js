// Debug mode state
let debugMode = 'auto';

window.toggleDebugView = function() {
    if (!serverCapabilities || !serverCapabilities.hasDebugEndpoints) {
        console.log('⚠️ Debug mode only available for BROKE Cluster');
        alert('Debug mode is only available when connected to a BROKE Cluster.');
        return;
    }

    const debugControls = document.getElementById('debugControls');
    const rawDebug = document.getElementById('rawDebug');
    const isVisible = debugControls.classList.contains('visible');

    if (isVisible) {
        setMode('auto');
        resetDebugSettings();
        debugControls.classList.remove('visible');
        rawDebug.classList.remove('visible');
    } else {
        debugControls.classList.add('visible');
        rawDebug.classList.add('visible');
    }
};

function resetDebugSettings() {
    const complexitySlider = document.getElementById('complexitySlider');
    const modelSelect = document.getElementById('modelSelect');
    if (complexitySlider) { complexitySlider.value = 0.5; updateComplexityValue(0.5); complexitySlider.disabled = false; complexitySlider.style.opacity = '1'; }
    if (modelSelect) { modelSelect.value = 'auto'; }
}

window.setMode = function(mode) {
    debugMode = mode;
    const autoBtn = document.getElementById('autoMode');
    const manualBtn = document.getElementById('manualMode');
    const manualControls = document.getElementById('manualControls');
    if (mode === 'auto') { autoBtn.classList.add('active'); manualBtn.classList.remove('active'); manualControls.style.display = 'none'; } else { autoBtn.classList.remove('active'); manualBtn.classList.add('active'); manualControls.style.display = 'block'; }
};

window.onModelSelectChange = function() {
    const modelSelect = document.getElementById('modelSelect');
    const complexitySlider = document.getElementById('complexitySlider');
    if (modelSelect.value !== 'auto') { modelSelect.style.borderColor = '#48bb78'; modelSelect.style.backgroundColor = '#f0fff4'; complexitySlider.disabled = true; complexitySlider.style.opacity = '0.5'; } else { modelSelect.style.borderColor = '#e2e8f0'; modelSelect.style.backgroundColor = 'white'; complexitySlider.disabled = false; complexitySlider.style.opacity = '1'; }
};

window.updateComplexityValue = function(value) {
    const complexity = parseFloat(value);
    let tier = 'Fast';
    if (complexity >= 0.85) tier = 'Premium';
    else if (complexity >= 0.4) tier = 'Balanced';
    document.getElementById('complexityValue').textContent = `${tier} (${complexity.toFixed(2)})`;
};

async function populateModelDropdown() {
    const modelData = await loadAvailableModels();
    if (!modelData) {
        const manualControls = document.getElementById('manualControls');
        if (manualControls) { const modelSelectGroup = manualControls.querySelector('.model-select-group'); if (modelSelectGroup) modelSelectGroup.style.display = 'none'; }
        return;
    }

    const modelSelect = document.getElementById('modelSelect');
    if (!modelSelect) return;
    const autoOption = modelSelect.querySelector('option[value="auto"]');
    modelSelect.innerHTML = '';
    modelSelect.appendChild(autoOption);

    const tiers = ['fast', 'balanced', 'premium'];
    tiers.forEach(tier => {
        if (modelData.models_by_tier[tier] && modelData.models_by_tier[tier].length > 0) {
            const optgroup = document.createElement('optgroup');
            optgroup.label = `${tier.charAt(0).toUpperCase() + tier.slice(1)} Tier`;
            modelData.models_by_tier[tier].forEach(model => {
                const option = document.createElement('option');
                option.value = model;
                option.textContent = model.replace('mlx-community/', '');
                optgroup.appendChild(option);
            });
            modelSelect.appendChild(optgroup);
        }
    });

    const hasMultipleTiers = tiers.filter(tier => modelData.models_by_tier[tier] && modelData.models_by_tier[tier].length > 0).length > 1;
    if (!hasMultipleTiers && modelData.models && modelData.models.length > 0) {
        modelSelect.innerHTML = '';
        modelSelect.appendChild(autoOption);
        modelData.models.forEach(model => {
            const option = document.createElement('option');
            option.value = model;
            option.textContent = model.replace('mlx-community/', '');
            modelSelect.appendChild(option);
        });
    }
}

window.initializeDebug = async function() {
    console.log('🔧 initializeDebug called with capabilities:', serverCapabilities);

    const hasDebugFeatures = serverCapabilities.hasComplexityEndpoint || serverCapabilities.hasModelsDebugEndpoint;
    console.log('🔧 hasDebugFeatures:', hasDebugFeatures);

    if (!hasDebugFeatures) {
        console.log('❌ Hiding debug button - no debug features');
        const debugButton = document.querySelector('button[onclick="toggleDebugView()"]');
        if (debugButton) debugButton.style.display = 'none';
        return;
    }

    console.log('✅ Debug features available');
    if (serverCapabilities.hasModelsDebugEndpoint || serverCapabilities.hasStandardModelsEndpoint) populateModelDropdown();
};
