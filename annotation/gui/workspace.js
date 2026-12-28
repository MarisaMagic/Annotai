const paths=require('./project_path');
const scope=server=>server==='sidecar'?'local':server;
const privateEndpoint=url=>/^http:\/\/127\.0\.0\.1:(\d+)\/?$/.test(url||'')&&![80,4096,28894,49374].includes(Number(url.match(/:(\d+)\/?$/)[1]));
exports.local=function(services,server,launch){
    const endpoint=services.Servers.Endpoint(scope(server));
    return !!server&&privateEndpoint(launch)&&endpoint&&endpoint.sameMachine&&endpoint.url.replace(/\/$/,'')===launch.replace(/\/$/,'');
};
exports.route=function(services,props,launch){
    const serverId=services.Servers.Current();
    if(!exports.local(services,serverId,launch)||!services.Server.IsLive()||!services.Server.CanWrite()||!props.sessionId||!props.directory)return null;
    const session=services.Sessions.Get(props.sessionId,serverId);
    if(!session||session.serverId!==serverId||!paths.equal(session.directory,props.directory))return null;
    return {serverId,sessionId:session.id,directory:session.directory};
};
exports.entry=function(services,changed,launch){
    let state={phase:'idle'};
    const attempts=new Map();
    const active=props=>{
        const tab=services.Tabs.List().find(t=>t.active);
        return tab&&tab.server===props.server&&paths.equal(tab.directory,props.directory)?tab:null;
    };
    return {
        state:()=>state,
        async start(props){
            props={...props,server:scope(props.server)};
            const tab=active(props);
            if(!tab||!exports.local(services,props.server,launch))return;
            const key=[props.server,tab.id,paths.key(props.directory)].join('|');
            const openTabs=new Set(services.Tabs.List().map(t=>t.id));
            for(const [key,attempt] of attempts)if(attempt.phase==='opened'&&!openTabs.has(attempt.tab))attempts.delete(key);
            const previous=attempts.get(key);
            if(tab.sessionId){services.Layout.OpenPanel('main',{sessionId:tab.sessionId});return;}
            if(!services.Composer.IsEmpty()){state={phase:'error',code:'workspace.draft.text',tab:tab.id};changed.Fire();return;}
            if(previous&&previous.phase==='opening')return;
            if(!services.Server.IsLive()||!services.Server.CanWrite()){state={phase:'error',code:'workspace.offline',tab:tab.id};changed.Fire();return;}
            // Idempotent session.create: a timeout can be retried without another empty session.
            if(!previous&&attempts.size>=32){state={phase:'error',code:'workspace.start.limit',tab:tab.id};changed.Fire();return;}
            const id=previous?previous.requestId:'ses_'+Date.now().toString(16)+Math.random().toString(16).slice(2).padEnd(14,'0');
            const owner={phase:'opening',tab:tab.id,requestId:id,server:props.server,directory:props.directory};attempts.set(key,owner);state=owner;changed.Fire();
            try{
                const response=await services.Server.RequestAsync('POST','/api/session',{id,location:{directory:props.directory}},{server:props.server,directory:props.directory});
                if(attempts.get(key)!==owner)return;
                if(!response.ok)throw Error(response.error||'Unable to create annotation session.');
                const session=response.json&&response.json.data;
                if(!session||session.id!==id||!session.location||!paths.equal(session.location.directory,props.directory))throw Error('Session workspace identity mismatch.');
                const now=active(props);
                if(!now||now.id!==tab.id||!services.Composer.IsEmpty()){attempts.set(key,{...owner,phase:'created'});if(state===owner)state={phase:'idle'};changed.Fire();return;}
                const opened=services.Tabs.Open({server:props.server,sessionId:id,focus:true});
                if(!opened)throw Error('Unable to open annotation session.');
                services.Layout.OpenPanel('main',{sessionId:id});attempts.set(key,{...owner,phase:'opened'});if(state===owner)state={phase:'idle'};changed.Fire();
            }catch(error){if(attempts.get(key)===owner){const failed={phase:'error',tab:tab.id,requestId:id,code:'workspace.start.error',message:String(error.message)};attempts.set(key,failed);if(state===owner)state=failed;changed.Fire();}}
        },
    };
};
