const model = require('./project_state');
exports.edit = async function (env, rename) {
    const state = env.state;
    if (state.project.phase !== 'ready' || model.saveBlocked(state.save)) return;
    const info = state.project.info; const generation = state.generation;
    const selected = state.categories.find(c => c.category_id === state.category);
    if (rename && !selected) return;
    const name = await env.Dialog.PromptAsync({ title: require('./strings').text(env,rename?'category.rename.prompt':'category.new.prompt'), initial: rename ? selected.name : '' });
    if (!name || generation !== env.state.generation || model.saveBlocked(state.save)) return;
    model.touch(state);
    const epoch=state.editEpoch;
    const operation = rename ? { op:'rename',category_id:selected.category_id,expected_version:selected.version,name } : { op:'create',name };
    try {
        const result = await env.bridge.call('categories.apply',{workspace_root:info.workspace_root,management_directory:info.management_directory,operations:[operation]},info.project_id);
        if (generation !== env.state.generation || state.editEpoch!==epoch || model.saveBlocked(state.save)) return;
        await env.actions.categories();
        if (generation !== env.state.generation || state.editEpoch!==epoch || model.saveBlocked(state.save)) return;
        if (!rename && result.changed[0]) state.category = result.changed[0].category_id;
    } catch (error) { if (generation === env.state.generation) state.message = String(error.message); }
    env.changed.Fire();
};
