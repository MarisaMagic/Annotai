const paths=require('./project_path');
// Store.Memory is shared by the host's windows, never persisted as a crash-stale lock.
exports.create=function(store,owner){
    return {
        publish(routes){
            const other=store.Get().owners.filter(row=>row.owner!==owner);
            if(routes.length&&other.length>=128)throw Error('Too many annotation windows with retained drafts.');
            const next=routes.length?[...other,{owner,routes:routes.map(r=>({server:r.serverId,root:paths.key(r.directory)}))}]:other;
            if(JSON.stringify(store.Get().owners)!==JSON.stringify(next))store.Set({owners:next});
        },
        locked(server,root){return store.Get().owners.some(row=>row.routes.some(r=>r.server===server&&r.root===paths.key(root)));},
    };
};
