const paths=require('./project_path');
exports.create=function(store,locked){
    const key=(server,root)=>server+'|'+paths.key(root);
    function find(server,root){return store.Get().entries.find(e=>e.key===key(server,root));}
    function check(server,root,management){
        if(typeof server!=='string'||!server||typeof root!=='string'||!root||management!==null&&(typeof management!=='string'||!management.trim()))throw Error('Invalid workspace management selection.');
        const current=find(server,root);
        if((current?current.management:null)===management)return;
        if(locked(server,root))throw Error('Workspace has a pending Human save or draft. Resolve it before changing management location.');
        if(!current&&management!==null&&store.Get().entries.length>=128)throw Error('Workspace management preference limit reached. Existing mappings were retained.');
    }
    return {
        get(server,root){const entry=find(server,root);return entry?entry.management:null;},
        check,
        set(server,root,management){
            check(server,root,management);
            const current=find(server,root);if((current?current.management:null)===management)return;
            const entries=store.Get().entries.filter(e=>e.key!==key(server,root));
            if(management!==null)entries.push({key:key(server,root),management});
            store.Set({entries});
        },
    };
};
