const model = require('./project_state');

// Pure routing plus production actions; callers may await in tests, native completion need not follow focus.
exports.deliver = async function (environments, fixed, image, result, operation) {
    const work = [];
    for (const env of environments) {
        const route = env.route;
        const project = env.state.project;
        if (!route || route.serverId !== fixed.serverId || route.sessionId !== fixed.targetId) continue;
        const info = project.info;
        if(['project.open','project.create'].includes(operation)){
            if(project.phase==='ready'&&info.project_id===fixed.projectId&&require('./project_path').equal(info.management_directory,fixed.management))continue;
            if(require('./project_path').equal(project.workspace_root||info&&info.workspace_root||route.directory,fixed.root)&&env.actions.projectChanged)work.push(env.actions.projectChanged(true));
            continue;
        }
        if(project.phase!=='ready')continue;
        if (info.project_id !== fixed.projectId || info.workspace_root !== fixed.root || info.management_directory !== fixed.management) continue;
        if (operation === 'images.index') {
            // A reindex keeps stable image IDs but may replace or remove the source token.
            work.push(env.actions.externalIndex(result));
            continue;
        }
        const record = env.state.image.record;
        const affected = image ? [image] : (result.images || result.entries || []);
        if(env.actions.agentResult&&['annotations.apply','annotations.apply_file','annotations.undo'].includes(operation))work.push(env.actions.agentResult(affected,result));
        if (record && affected.some(item => item.image_id === record.image_id && (!item.content_version || item.content_version === record.content_version))) {
            work.push(env.actions.externalUpdate(model.identity(env.state), result));
        }
        if (operation === 'categories.apply') work.push(env.actions.refresh());
    }
    await Promise.all(work);
};
