exports.matches = (current, result) => ['generation','key','image_id','content_version'].every(key => current[key] === result[key]);
exports.pending = (request, identity, operation = 'annotations.apply') => ({ phase: 'submitting', request: JSON.parse(JSON.stringify(request)), identity: { ...identity }, operation });
exports.failed = (pending, message) => ({ ...pending, phase: 'error', message });
exports.saveBusy = save => ['submitting','resolving'].includes(save.phase);
exports.saveBlocked = save => exports.saveBusy(save) || save.phase === 'error';
exports.canEvict = state => !exports.saveBlocked(state.save) && state.interaction.phase==='idle';
exports.touch = state => { state.editEpoch = (state.editEpoch || 0) + 1; };
exports.identity = state => ({ generation: state.generation, key: state.project.phase === 'ready' ? state.project.key : '', image_id: state.image.record && state.image.record.image_id, content_version: state.image.record && state.image.record.content_version });
exports.initial = () => ({ generation: 0, editEpoch: 0, requests: {}, thumbnails: {}, project: { phase: 'uninitialized' }, image: { phase: 'empty' }, interaction: { phase: 'idle' }, save: { phase: 'idle' }, tool: 'select', transform: { mode: 'fit' }, categories: [], category: null, gallery: [], cursor: null, history: [], revision: 0, inspector:'closed', visibility:{phase:'visible',hidden:[]}, follow:{phase:'following',latest:null} });
