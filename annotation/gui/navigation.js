const model=require('./project_state');
exports.create=function(env,api,call,gallery,select){
    const state=()=>env.state;
    const blocked=()=>model.saveBlocked(state().save);
    return {
        async browse(cursor=null,base=0,trail=[]){
            if(blocked())return;
            const ticket={identity:model.identity(state()),epoch:state().editEpoch};
            state().requests.browse=ticket;
            const valid=()=>state().requests.browse===ticket&&model.matches(model.identity(state()),ticket.identity)&&state().editEpoch===ticket.epoch&&!blocked()&&state().interaction.phase==='idle';
            try{
                const result=await call('images.list',{limit:200,cursor});
                if(!valid())return;
                const records=result.images.slice().sort((a,b)=>a.source_path<b.source_path?-1:a.source_path>b.source_path?1:0);
                state().browser={phase:result.next_cursor?'partial':'complete',records,cursor:result.next_cursor,start:cursor,base,trail,revision:result.revision};
                state().galleryOffset=base;
                await api.galleryWindow(base);
            }catch(error){if(valid()){state().message=String(error.message);env.changed.Fire();}}
        },
        async galleryWindow(offset){
            if(blocked()||!state().browser)return;
            const browser=state().browser;
            const start=Math.max(0,Math.floor((offset-(browser.base||0))/8)*8);
            state().galleryOffset=(browser.base||0)+start;
            await gallery(null,false,{images:browser.records.slice(start,start+8),revision:browser.revision,next_cursor:start+8<browser.records.length?'window:'+String(start+8):browser.cursor},true);
        },
        async refreshBrowser(external=false,minRevision=0){
            const browser=state().browser;
            if(!browser||!external&&(blocked()||state().interaction.phase!=='idle'))return;
            const project=state().project, ticket={};
            state().requests.browserRefresh=ticket;
            const valid=()=>state().project===project&&state().browser===browser&&state().requests.browserRefresh===ticket&&state().lifecycle!=='disposed';
            try{
                let start=browser.start||null,base=browser.base||0,trail=browser.trail||[];
                let result=await call('images.list',{limit:200,cursor:start});
                if(!valid()||result.revision<Math.max(minRevision,browser.revision,state().browserEventRevision||0))return;
                const anchor=state().image.record&&state().image.record.image_id;
                // Index insertion can shift a segment boundary by up to one indexing batch.
                // Search only the neighboring segment; never scan the whole project or guess IDs.
                if(anchor&&!result.images.some(r=>r.image_id===anchor)&&result.next_cursor){
                    const next=await call('images.list',{limit:200,cursor:result.next_cursor});
                    if(!valid()||next.revision!==result.revision)return;
                    if(next.images.some(r=>r.image_id===anchor)){
                        trail=[...trail,{cursor:start,base}];base+=result.images.length;start=result.next_cursor;result=next;
                    }
                }
                if(!valid())return;
                if(anchor&&!result.images.some(r=>r.image_id===anchor)){
                    state().message=require('./strings').text(env,'browse.refresh.required');env.changed.Fire();return;
                }
                const records=result.images.slice().sort((a,b)=>a.source_path<b.source_path?-1:a.source_path>b.source_path?1:0);
                state().browser={phase:result.next_cursor?'partial':'complete',records,cursor:result.next_cursor,start,base,trail,revision:result.revision};
                const index=Math.max(0,records.findIndex(r=>r.image_id===anchor));
                const offset=Math.floor(index/8)*8;state().galleryOffset=base+offset;
                await gallery(null,external,{images:records.slice(offset,offset+8),revision:result.revision,next_cursor:offset+8<records.length?'window:'+String(offset+8):result.next_cursor});
            }catch(error){if(valid()){state().message=String(error.message);env.changed.Fire();}}
        },
        async navigate(direction){
            if(blocked()||state().interaction.phase!=='idle')return;
            api.takeover();model.touch(state());
            const ticket={};const epoch=state().editEpoch;
            state().requests.navigation=ticket;
            const valid=()=>state().requests.navigation===ticket&&state().editEpoch===epoch&&!blocked();
            const selected=state().image.record;
            let browser=state().browser;
            if(!browser){
                const index=state().gallery.findIndex(r=>selected&&r.image_id===selected.image_id);
                const target=state().gallery[index+direction];if(target)await select(target);return;
            }
            const index=browser.records.findIndex(r=>selected&&r.image_id===selected.image_id);
            let next=index+direction;
            if(next>=browser.records.length&&browser.cursor){
                const trail=browser.trail||[];
                if(trail.length>=256){state().message=require('./strings').text(env,'browse.limit');env.changed.Fire();return;}
                await api.browse(browser.cursor,(browser.base||0)+browser.records.length,[...trail,{cursor:browser.start||null,base:browser.base||0}]);
                if(!valid()||state().browser===browser)return;
                browser=state().browser;next=0;
            }
            if(next<0&&(browser.trail||[]).length){
                const trail=browser.trail;const previous=trail[trail.length-1];
                await api.browse(previous.cursor,previous.base,trail.slice(0,-1));
                if(!valid()||state().browser===browser)return;
                browser=state().browser;next=browser.records.length-1;
            }
            const target=browser.records[next];if(!target||!valid())return;
            const offset=(browser.base||0)+Math.floor(next/8)*8;
            if(offset!==(state().galleryOffset||0))await api.galleryWindow(offset);
            if(valid()&&state().browser===browser)await select(target);
        },
    };
};
