exports.matches = (current, result) => ['generation','key','image_id','content_version'].every(key => current[key] === result[key]);
exports.pending = (request, identity, operation = 'annotations.apply') => ({ phase: 'submitting', request: JSON.parse(JSON.stringify(request)), identity: { ...identity }, operation });
exports.failed = (pending, message) => ({ ...pending, phase: 'error', message });
exports.identity = state => ({ generation: state.generation, key: state.project.phase === 'ready' ? state.project.key : '', image_id: state.image.record && state.image.record.image_id, content_version: state.image.record && state.image.record.content_version });
exports.initial = () => ({ generation: 0, project: { phase: 'uninitialized' }, image: { phase: 'empty' }, interaction: { phase: 'idle' }, save: { phase: 'idle' }, tool: 'select', transform: { mode: 'fit' }, categories: [], category: null, gallery: [], cursor: null, history: [], revision: 0 });
