const model = require('./project_state');
const bridge = require('./bridge');
const interaction = require('./interaction');
const presentation = require('./presentation');

exports.create = function (env) {
    const fire = () => env.changed.Fire();
    const state = () => env.state;
    const identity = () => model.identity(state());
    const current = id => state().lifecycle!=='disposed' && model.matches(identity(), id);
    const project = () => state().project.info;
    const location = () => ({ workspace_root: project().workspace_root, management_directory: project().management_directory });
    const call = (op, payload, info = project()) => {
        if(env.canWrite&&!env.canWrite())throw Error('Annotation project is read-only or unavailable.');
        const retained=state().save.info===info&&model.saveBlocked(state().save);
        if(env.preferences&&env.route&&!retained&&!require('./project_path').equal(env.preferences.get(env.route.serverId,env.route.directory),state().project.preference))throw Error('Workspace management selection changed; reload annotations before continuing.');
        return env.bridge.call(op,{workspace_root:info.workspace_root,management_directory:info.management_directory,...payload},info.project_id);
    };
    const message = error => { state().message = String(error.message || error); fire(); };
    const blocked = () => model.saveBlocked(state().save);
    const t = key => require('./strings').text(env,key);
    function viewRequest(channel) {
        const ticket={identity:identity(),epoch:state().editEpoch};
        state().requests[channel]=ticket;
        return () => current(ticket.identity) && state().requests[channel]===ticket && state().editEpoch===ticket.epoch && !blocked() && !state().sourceUpdate && state().interaction.phase==='idle';
    }
    function unavailable(error, outcome) {
        env.selected.clear();
        state().image={phase:'error',record:state().image.record,message:String(error.message || error),resolution:{phase:'known',outcome}};
        state().pointer=null;
    }
    async function pages(op, field, payload, max = 2000, valid = () => true) {
        const info = project(); let cursor = null; const values = []; let revision = null;
        do {
            if (!valid()) return null;
            const page = await call(op, { ...payload, cursor, limit: 200 }, info);
            if (!valid()) return null;
            const nextRevision = page.revision === undefined ? page.current_revision : page.revision;
            if (revision !== null && revision !== nextRevision) throw new Error('Project changed during pagination; refresh again.');
            revision = nextRevision; values.push(...page[field]); cursor = page.next_cursor;
            if (values.length > max || (values.length === max && cursor)) throw new Error(field + ' exceeds the explicit GUI budget (' + max + '); nothing silently truncated.');
        } while (cursor);
        return { values, revision };
    }
    async function refreshObjects(id, valid = () => current(id)) {
        const pending=state().pendingRefresh;
        const result = await pages('annotations.list','objects',{ image_id: id.image_id, content_version: id.content_version }, 1000,valid);
        if (!result || !valid()) return;
        const sourceUpdate = state().sourceUpdate;
        if (sourceUpdate && (sourceUpdate.record.content_version !== id.content_version || sourceUpdate.record.status !== 'ready')) return;
        if (result.revision < state().revision) throw new Error('A newer project revision arrived during load. Refresh the image before editing.');
        state().image = { ...state().image, objects: result.values };
        state().revision = result.revision;
        if(pending && state().pendingRefresh===pending && model.matches(pending.identity,id))state().pendingRefresh=null;
        fire();
        return true;
    }
    async function categories(valid = viewRequest('categories')) {
        const id = identity();
        const result = await pages('categories.list','categories',{},2000,valid);
        if (!result || !current(id) || !valid()) return;
        state().categories = result.values;
        if (!result.values.some(c => c.category_id === state().category)) state().category = result.values[0] ? result.values[0].category_id : null;
        fire();
    }
    async function gallery(cursor = null, external = false, window, background = false) {
        if (blocked() && !external) return;
        const projectState=state().project;
        const request={phase:'loading',cursor};
        state().galleryRequest=request;
        const active=()=>state().project===projectState && state().galleryRequest===request && state().lifecycle!=='disposed';
        let result;
        try { result = window || await call('images.list',{ cursor, limit: 8 }); }
        catch (error) { if (active()) { state().galleryRequest={phase:'error',message:String(error.message)}; message(error); } return; }
        if (!active()) return;
        state().gallery = result.images; state().cursor = result.next_cursor;
        state().galleryCursor = cursor; state().revision = Math.max(state().revision,result.revision);
        env.thumbnails.clear(); state().thumbnails={};
        for(const record of result.images) state().thumbnails[record.image_id]={phase:record.status==='ready'?'loading':'unavailable'};
        fire();
        // Foreground pixels must not wait behind an entire thumbnail page. Keep
        // background work serial and ownership-cancelled between every decode.
        const load=async()=>{for (const record of result.images) {
            if (!active()) return;
            if (record.status !== 'ready') continue;
            try {
                const preview = await call('images.preview',{ image_id: record.image_id, content_version: record.content_version, max_side: 160 });
                if (!active()) return;
                const handle = env.Images.FromEncoded(new Uint8Array(preview.encoded));
                if (!handle) throw new Error('Host refused thumbnail.');
                env.thumbnails.put(record.image_id,handle,preview.width*preview.height*4);
                state().thumbnails[record.image_id]={phase:'ready'};
                fire();
            } catch (error) { if (active()) { state().thumbnails[record.image_id]={phase:'error',message:String(error.message)}; state().message = String(error.message); fire(); } }
        }
        if (active()) state().galleryRequest={phase:'ready',cursor};
        };
        // At most one thumbnail decode per editor, including rapid window
        // replacements. Superseded windows exit before issuing another call.
        const previous=env.thumbnailWork;
        const work=(async()=>{if(previous)await previous;if(active())await load();})();
        env.thumbnailWork=work;
        if(!background)await work;
    }
    async function select(record, automatic = false) {
        if (blocked()) { message(t('pending.resolve')); return; }
        if(!automatic)api.takeover();
        model.touch(state());
        state().generation++; const id = { ...identity(), image_id: record.image_id, content_version: record.content_version };
        state().save={phase:'idle'};
        state().externalUpdate=null;
        state().pendingRefresh=null;
        state().sourceUpdate=null;
        state().sourceRevision=0;
        const cacheKey=[state().project.key,record.image_id,record.content_version].join('|');
        const prior=env.selected.get(cacheKey);
        if(prior&&env.Images.State&&env.Images.State(prior.handle).status==='failed')env.selected.drop(cacheKey);
        const cached=env.selected.get(cacheKey);
        state().interaction = { phase: 'idle' }; state().transform = { mode: 'fit' }; state().pointer = null;
        state().image = { phase: 'loading', record }; state().history = []; fire();
        if (record.status !== 'ready') { state().image = { phase: 'error', record, message: record.reason || 'Source unavailable' }; fire(); return; }
        try {
            const preview=cached||await call('images.preview',{image_id:record.image_id,content_version:record.content_version});
            if(!current(id))return;
            // Recheck current objects/source AFTER preview work; another session
            // or external file edit may have changed them while it was decoding.
            if(!await refreshObjects(id)||!current(id))return;
            if (!current(id)) return;
            const handle = cached?cached.handle:env.Images.FromEncoded(new Uint8Array(preview.encoded));
            if (!handle) throw new Error('Host refused preview image.');
            if(!cached)env.selected.put(cacheKey,handle,preview.width*preview.height*4,{width:preview.width,height:preview.height});
            state().image = {...state().image,phase:'loading',record,preview:{width:preview.width,height:preview.height},handle};
            if (current(id)) { state().image={...state().image,phase:'ready'}; fire(); await settle(); }
        } catch (error) { if (current(id)) { if(env.selected.drop)env.selected.drop(cacheKey);state().image = { phase: 'error', record, message: String(error.message) }; fire(); } }
    }
    async function open(create, chosen) {
        if(env.canWrite&&!env.canWrite()){message(t('workspace.offline'));return;}
        if (blocked()||state().interaction.phase!=='idle') { message(t('pending.resolve')); return; }
        const route=env.route&&{...env.route};
        if(!route||!route.serverId||!route.sessionId||!route.directory){state().project={phase:'error',message:t('workspace.required')};fire();return;}
        if(chosen&&!require('./project_path').equal(chosen.workspace_root,route.directory)){state().project={phase:'error',message:t('workspace.mismatch')};fire();return;}
        const root=route.directory;
        const management=env.preferences?env.preferences.get(route.serverId,root):null;
        model.touch(state());
        state().generation++; const generation = state().generation;
        const sameRoute=()=>state().lifecycle!=='disposed'&&state().generation===generation&&env.route&&['serverId','sessionId','directory'].every(k=>env.route[k]===route[k]);
        const valid=()=>sameRoute()&&(!env.preferences||require('./project_path').equal(env.preferences.get(route.serverId,root),management))&&(!env.canWrite||env.canWrite());
        const opening={phase:'loading',preference:management};
        env.selected.clear(); env.thumbnails.clear(); state().project=opening; state().image = { phase: 'empty' }; state().gallery = []; state().categories = []; state().history = []; state().save = { phase: 'idle' }; state().externalUpdate=null; state().sourceUpdate=null; state().sourceRevision=0; state().pendingRefresh=null; fire();
        try {
            const resolved=await env.bridge.call('project.resolve',{workspace_root:root,management_directory:management||null});
            if(!valid())return;
            const info = await env.bridge.call(create ? 'project.create' : 'project.open',resolved);
            if (!valid()) return;
            if(!require('./project_path').equal(info.workspace_root,resolved.workspace_root)||!require('./project_path').equal(info.management_directory,resolved.management_directory))throw Error(t('workspace.mismatch'));
            state().project = { phase: 'ready', info,preference:management,key: [info.workspace_root,info.management_directory,info.project_id].join('|') };
            state().revision = info.revision; state().message = ''; fire();
            state().galleryOffset=0;state().galleryTrail=[];
            state().browser=null;state().browserEventRevision=0;state().agentIssue=null;
            state().follow={phase:'following',latest:null};state().lastSaved=null;state().visibility={phase:'visible',hidden:[]};
            await categories(); if (valid()) await api.browse();
            if(valid()&&state().gallery[0])await select(state().gallery[0],true);
        } catch (error) { if (valid()) { state().project = { phase: !create&&/^project_not_found(?=:|$)/.test(error.message)?'missing':'error', message: String(error.message),workspace_root:root,management_directory:management,preference:management }; fire(); } }
        finally{
            if(sameRoute()&&state().project===opening){state().project={phase:'uninitialized',preference:management};fire();}
            if(sameRoute()&&env.preferences&&!require('./project_path').equal(env.preferences.get(route.serverId,root),management))state().projectSync={phase:'pending'};
            if(sameRoute())await api.syncProject();
        }
    }
    async function save(pending, retry) {
        const attempt={...pending,phase:'submitting'};
        const owned=()=>current(pending.identity) && state().save===attempt;
        state().save = attempt; fire();
        try {
            let outcome = null;
            if (retry) {
                outcome = (await call('annotations.submission',{ submission_id: pending.request.submission_id },pending.info)).outcome;
                if (!owned()) return;
            }
            if (!outcome) {
                outcome = await call(pending.operation,pending.request,pending.info);
                if (!owned()) return;
            }
            attempt.knowledge={phase:'known',outcome};
            const successful = outcome.status === 'changed' || outcome.status === 'noop';
            let reloadError=null;
            if (successful && !state().sourceUpdate) {
                try { await refreshObjects(pending.identity,owned); }
                catch(error) { if(!owned())return; reloadError=error; unavailable(error,outcome); }
                if (!owned()) return;
            }
            state().save = successful ? { phase: 'saved', outcome } : model.failed(pending, outcome.status + ': ' + outcome.issues.map(i => i.code).join(', ') + '. Exact retry replays this outcome; cancel draft then refresh to resolve.');
            state().interaction = successful ? { phase: 'idle', selected: state().interaction.selected } : { ...state().interaction, phase: 'error' };
            state().message = successful ? '' : state().save.message;
            if(successful)state().lastSaved={revision:outcome.revision,image_id:pending.identity.image_id};
            if(reloadError) state().message+='; current image unavailable: '+reloadError.message+'. Navigate or reindex the source.';
            if (successful && state().history.length) api.history();
            fire();
            if (successful) await settle();
        } catch (error) {
            if (owned()) { state().save = model.failed(attempt,String(error.message)); state().interaction = { ...state().interaction, phase: 'error' }; state().pointer=null; fire(); }
        }
    }
    function submit(operations, operation = 'annotations.apply', extra = {}) {
        if (state().image.phase !== 'ready' || blocked() || state().sourceUpdate) return;
        api.takeover();
        model.touch(state());
        const id = identity();
        const pending = { ...model.pending({ ...location(), submission_id: bridge.id(), image_id: id.image_id, content_version: id.content_version, ...(operation === 'annotations.apply' ? { operations } : extra) },id,operation), info: { ...project() } };
        save(pending,false);
    }
    async function reconcileSource() {
        const pending = state().sourceUpdate;
        if (!pending || blocked() || state().interaction.phase !== 'idle') return;
        const record = pending.record;
        state().pendingRefresh=null; // A source reload reads current objects; old-token events cannot follow it.
        model.touch(state());
        state().generation++;
        env.selected.clear();
        state().image = { phase: 'loading', record };
        state().interaction = { phase: 'idle' };
        state().history = [];
        state().pointer = null;
        const loading = { ...pending, phase: 'loading' };
        state().sourceUpdate = loading;
        const nextId = identity();
        const epoch = state().editEpoch;
        const valid = () => current(nextId) && state().sourceUpdate === loading && state().editEpoch === epoch && !blocked() && state().interaction.phase === 'idle';
        const superseded = () => {
            if (valid()) return false;
            if (current(nextId) && state().sourceUpdate === loading && !blocked() && state().interaction.phase === 'idle') {
                env.selected.clear();
                state().image = { phase: 'error', record, message: 'Source reload superseded by an editor change. Refresh or Cancel to reload.' };
                state().sourceUpdate = { ...pending, phase: 'pending' };
                fire();
            }
            return true;
        };
        fire();
        if (record.status !== 'ready' || !record.content_version) {
            state().image = { phase: 'error', record, message: record.reason || 'Source unavailable after indexing.' };
            state().sourceUpdate = null;
            fire();
            return;
        }
        try {
            const preview = await call('images.preview', { image_id: record.image_id, content_version: record.content_version });
            if (superseded()) return;
            const handle = env.Images.FromEncoded(new Uint8Array(preview.encoded));
            if (!handle) throw new Error('Host refused updated source preview.');
            env.selected.put(record.image_id, handle, preview.width * preview.height * 4);
            state().image = { phase: 'loading', record, preview: { width: preview.width, height: preview.height }, handle, objects: [] };
            await refreshObjects(nextId, valid);
            if (superseded()) return;
            state().image = { ...state().image, phase: 'ready' };
            state().sourceUpdate = null;
            fire();
        } catch (error) {
            if (superseded()) return;
            env.selected.clear();
            state().image = { phase: 'error', record, message: String(error.message || error) };
            state().sourceUpdate = null;
            fire();
        }
    }
    async function settle() {
        if(await api.syncProject())return;
        await reconcileSource();
        await api.consumeFollow();
        const pending=state().pendingRefresh;
        if (!pending) return;
        if (!current(pending.identity)) { if(state().pendingRefresh===pending)state().pendingRefresh=null; return; }
        if (pending.loading || blocked() || state().sourceUpdate || state().interaction.phase!=='idle' || state().image.phase!=='ready') return;
        pending.loading=true;
        const validRead=viewRequest('objects');
        const valid=()=>state().pendingRefresh===pending && validRead();
        try {
            if(await refreshObjects(pending.identity,valid)) {
                if(valid())state().pendingRefresh=null;
            }
        } catch(error) { if(valid())message(error); }
        finally { pending.loading=false; if(state().pendingRefresh===pending && !validRead() && current(pending.identity) && !blocked() && !state().sourceUpdate && state().interaction.phase==='idle') await settle(); }
    }
    const api = {
        open, select, categories, gallery,
        async projectChanged(force=false){
            if(!env.preferences||!env.route)return;
            if(!force&&require('./project_path').equal(env.preferences.get(env.route.serverId,env.route.directory),state().project.preference))return;
            state().projectSync={phase:'pending'};fire();return api.syncProject();
        },
        async syncProject(){
            if(!state().projectSync||state().projectSync.phase!=='pending'||blocked()||state().interaction.phase!=='idle'||['loading','scheduled'].includes(state().project.phase))return false;
            state().projectSync={phase:'idle'};await open(false);return true;
        },
        takeover() { state().follow=require('./follow').step(state().follow,{type:'manual'}); },
        async agentResult(affected,result) {
            const image=affected[affected.length-1];
            if(!image||!image.image_id||!image.content_version)return;
            if((result.issues||[]).length||result.failed||result.conflicts||['conflict','failed','partial'].includes(result.status)){
                state().agentIssue={image_id:image.image_id,status:result.status||'failed',issues:(result.issues||[]).length+(result.failed||0)+(result.conflicts||0),submission_id:result.submission_id||null};
                fire();return;
            }
            if(!['changed','noop'].includes(result.status))return;
            const revision=result.current_revision===undefined?result.revision:result.current_revision;
            state().follow=require('./follow').step(state().follow,{type:'result',target:{image_id:image.image_id,content_version:image.content_version,revision:revision||0}});
            fire();await api.consumeFollow();
        },
        async consumeFollow() {
            const follow=state().follow;
            if(!follow||follow.phase!=='following'||!follow.latest||blocked()||state().sourceUpdate||state().interaction.phase!=='idle')return;
            if(env.Layout.PanelState&&!['visible','selected'].includes(env.Layout.PanelState('main',env.route&&env.route.sessionId)))return;
            const latest=follow.latest;
            const record=state().image.record;
            if(record&&record.image_id===latest.image_id)return;
            const records=state().browser?state().browser.records:state().gallery;
            const target=records.find(r=>r.image_id===latest.image_id&&r.content_version===latest.content_version&&r.status==='ready');
            if(!target)return;
            const epoch=state().editEpoch;
            const browser=state().browser;
            if(browser){
                const offset=(browser.base||0)+Math.floor(records.indexOf(target)/8)*8;
                if(offset!==(state().galleryOffset||0))await api.galleryWindow(offset);
            }
            if(state().follow!==follow||state().editEpoch!==epoch||blocked())return;
            await select(target,true);
        },
        editView(change, automatic = false) { if(blocked())return;if(!automatic)api.takeover(); model.touch(state());state().interaction={phase:'idle',selected:state().interaction.selected};state().pointer=null;change();fire();return settle(); },
        wheelZoom(event) {
            if(state().image.phase!=='ready'||!Number.isFinite(event.dy)||!event.dy)return;
            const viewport=require('./viewport');
            // Deltas are logical points (including precise trackpad deltas). Read
            // current state, not the last rendered closure: several events can
            // arrive before the next frame. Equal opposite deltas undo exactly.
            const factor=Math.exp(Math.max(-Math.log(4),Math.min(Math.log(4),-event.dy*Math.log(1.1)/40)));
            return api.editView(()=>{state().transform={mode:'free',...viewport.zoom(viewport.transform(state(),env.bounds),factor,event.x,event.y)};});
        },
        // Task8 refresh hook: call only for the matching affected image. No focus, scroll, or viewport follow.
        async externalUpdate(id,result) {
            if(!current(id))return;
            state().externalUpdate={submission_id:result.submission_id||null,status:result.status||'dataset',issues:(result.issues||[]).length+(result.conflicts||0)+(result.failed||0),revision:result.current_revision===undefined?result.revision:result.current_revision};
            fire();
            // Do not touch epoch, save owner, draft or viewport. Existing refresh completion predicates own reads.
            state().pendingRefresh={identity:{...id},event:state().externalUpdate,loading:false};
            await settle();
        },
        async externalIndex(result) {
            if (state().project.phase !== 'ready' || state().lifecycle === 'disposed') return;
            if(result.revision<Math.max(state().sourceRevision||0,state().browserEventRevision||0,state().browser?state().browser.revision:0))return;
            state().browserEventRevision=result.revision;
            const selected = state().image.record;
            const record = selected && result.entries.find(entry => entry.image_id === selected.image_id);
            let update = Promise.resolve();
            const obsolete=result.revision<(state().sourceRevision||0);
            if (record && !obsolete) {
                state().sourceRevision=result.revision;
                const changed = record.content_version !== selected.content_version || record.status !== 'ready' || state().image.phase !== 'ready' || state().sourceUpdate;
                if (changed) {
                    // Keep Human identity, draft, epoch and attempt untouched until resolution releases them.
                    state().sourceUpdate = { phase: 'pending', record: { ...record }, revision: result.revision };
                    state().externalUpdate = { status: 'source_changed', issues: record.status === 'ready' ? 0 : 1, submission_id: null, revision: result.revision };
                    fire();
                    update = reconcileSource();
                } else {
                    update = api.externalUpdate(identity(), result);
                }
            }
            // Gallery/source availability must not depend on querying objects with the obsolete token.
            if(state().browser)await Promise.all([update,api.refreshBrowser(true,result.revision)]);
            else await Promise.all([update, gallery(state().galleryCursor, true)]);
        },
        async refreshImage(id) {
            if(!current(id) || state().image.phase!=='ready' || blocked() || state().sourceUpdate || state().interaction.phase!=='idle')return;
            const valid=viewRequest('objects');
            try{await refreshObjects(id,valid);}catch(error){if(valid())message(error);}
        },
        async indexPaths() {
            if (blocked()) { message(t('pending.resolve')); return; }
            const id=identity();
            const text=await env.Dialog.PromptAsync({title:t('image.paths.prompt'),placeholder:'D:/images/example.jpg'});
            if (!text || !current(id) || blocked()) return;
            await api.indexBatch(text.split(/\r?\n/).map(p=>p.trim()).filter(Boolean),id);
        },
        async indexBatch(paths,id) {
            if(blocked() || !current(id))return;
            model.touch(state());
            if (paths.length > 200) { message('Selected ' + paths.length + ' images. Limit is 200; select a smaller explicit batch. None indexed.'); return; }
            try { const result = await call('images.index',{ paths }); if (current(id)) { state().message = 'Indexed ' + result.entries.length + ' explicit sources.'; await api.externalIndex(result); } } catch (error) { if (current(id)) message(error); }
        },
        async index() {
            if (blocked()) { message(t('pending.resolve')); return; }
            const id = identity();
            const paths = await env.Workspace.PickFileAsync({ title: t('image.add.prompt'), multiple: true, extensions: ['jpg','jpeg','png'] });
            if (!paths || !current(id) || blocked()) return;
            await api.indexBatch(paths,id);
        },
        async history() {
            if (state().image.phase !== 'ready' || blocked() || state().interaction.phase!=='idle') return;
            const id = identity();
            const valid=viewRequest('history');
            try { const result = await pages('annotations.history','history',{ image_id: id.image_id },2000,valid); if (result && valid()) { state().history = result.values.slice().reverse(); fire(); return state().history; } } catch (error) { if (valid()) message(error); }
            return null;
        },
        undo(target) { submit(null,'annotations.undo',{ revision: target.revision, ordinal: target.ordinal }); },
        submit, retry() { if (state().save.phase === 'error') {model.touch(state());return save(state().save,true);} },
        async cancel() {
            if (model.saveBusy(state().save)) return;
            model.touch(state());
            if (state().save.phase === 'error') {
                const pending = state().save;
                const attempt={...pending,phase:'resolving',stage:'lookup'};
                const owned=()=>current(pending.identity) && state().save===attempt;
                state().save=attempt;fire();
                let outcome;
                try {
                    // Never abandon an unknown timeout without first checking the durable outcome.
                    outcome=(await call('annotations.submission',{submission_id:pending.request.submission_id},pending.info)).outcome;
                    if (!owned()) return;
                } catch (error) { if(owned()){state().save=model.failed(attempt,String(error.message));fire();}return; }
                attempt.stage='reload';attempt.knowledge={phase:'known',outcome};fire();
                try { if (!state().sourceUpdate) await refreshObjects(pending.identity,owned); }
                catch(error) { if(!owned())return;unavailable(error,outcome);state().message='Draft resolved; current source unavailable: '+error.message+'. Navigate or reindex the source.'; }
                if(!owned())return;
                state().save={phase:'idle',resolution:{phase:'known',outcome}};
                state().interaction={phase:'idle'};state().pointer=null;fire();await settle();return;
            }
            state().save = { phase: 'idle' }; state().interaction = { phase: 'idle' }; fire();
            state().pointer=null;await settle();
        },
        async refresh() {
            if (state().project.phase !== 'ready' || blocked() || state().interaction.phase!=='idle') return;
            if (state().sourceUpdate) {
                await Promise.all([reconcileSource(),state().browser?api.refreshBrowser(true):gallery(state().galleryCursor,true)]);
                return;
            }
            const id=identity();
            const valid=viewRequest('manualRefresh');
            try { await categories(valid); if(!valid())return; if(state().image.phase==='ready')await refreshObjects(id,valid); if(!valid())return; if(state().browser)await api.refreshBrowser();else await gallery(state().galleryCursor); }
            catch(error){if(valid())message(error);}
        },
        async export() {
            if (blocked() || state().interaction.phase !== 'idle') { message(t('export.finish')); return; }
            if (!state().gallery.length) return;
            const id = identity(); const info = { ...project() }; const image_ids = state().gallery.map(i => i.image_id);
            const scope=state().gallery.map(i=>i.image_id+'|'+i.content_version).join(';');
            const destination = await env.Dialog.PromptAsync({ title: t('export.scope')+' · '+image_ids.length, placeholder: 'D:/exports/new-subset' });
            if (!destination || !current(id) || blocked() || state().interaction.phase!=='idle'||state().gallery.map(i=>i.image_id+'|'+i.content_version).join(';')!==scope) return;
            try { const result = await call('coco.export',{ image_ids, destination },info); if (current(id)) { state().message = 'Exported ' + result.exported + '/' + result.selected + ' images, ' + result.annotations + ' boxes; failed ' + result.failed + ', unprocessed ' + result.unprocessed + '. Quality not verified.'; fire(); } } catch (error) { if (current(id)) message(error); }
        },
        pointer(type,event,transform) {
            if (state().image.phase !== 'ready' || blocked()) return;
            if (state().sourceUpdate) {
                // Preserve the old-coordinate gesture for explicit Cancel; never submit it on the new source.
                if (type === 'up' && event.cancelled) api.cancel();
                return;
            }
            if (type === 'down' && event.button && !['left','middle'].includes(event.button)) return;
            if(type==='down'){api.takeover();model.touch(state());}
            const r = state().image.record;
            state().pointer = { x: event.x, y: event.y, width: env.bounds.width, height: env.bounds.height };
            const visible=presentation.visible(state());
            if(state().interaction.selected&&!visible.some(o=>o.object_id===state().interaction.selected))state().interaction={phase:'idle'};
            const result = interaction.step(state().interaction,{ ...event, type: event.cancelled ? 'cancel' : type, tool: event.button === 'middle' ? 'pan' : state().tool },{ width:r.raw_width,height:r.raw_height,category:state().category,objects:visible,transform });
            state().interaction = result.state;
            if (type === 'down') env.Layout.Focus('annotai-viewport');
            for (const effect of result.effects) { if (effect.type === 'transform') state().transform = { mode:'free',...effect.transform }; if (effect.type === 'submit') submit(effect.operations); }
            fire();
            if(state().interaction.phase==='idle')settle();
        },
        deleteSelected() { const o = presentation.visible(state()).find(o => o.object_id === state().interaction.selected); if (o) submit([{op:'delete',object_id:o.object_id,expected_version:o.version}]); },
        classSelected() { const o = presentation.visible(state()).find(o => o.object_id === state().interaction.selected); if (o && state().category) submit([{op:'update',object_id:o.object_id,expected_version:o.version,category_id:state().category,bbox:o.bbox}]); },
        key(event) {
            state().lastKey=event.keyName;
            if (env.Composer.Focused()) return;
            if (event.keyName === 'Escape') { api.cancel(); return; }
            if(blocked())return;
            if(event.keyName==='mod+z'){api.quickUndo();return;}
            if(event.ctrl||event.meta||event.alt||event.mod)return;
            const tool={v:'select',r:'draw',h:'pan'}[event.keyName.toLowerCase()];
            if(tool){api.editView(()=>{state().tool=tool;});return;}
            if(event.keyName==='e'){api.toggleVisibility();return;}
            if (event.keyName === 'Delete') api.deleteSelected();
            if (event.keyName === 'Home'||event.keyName==='0') api.editView(()=>{state().transform = { mode: 'fit' };});
            if (event.keyName === 'ArrowLeft' || event.keyName === 'ArrowRight') {
                api.navigate(event.keyName==='ArrowRight'?1:-1);
            }
            fire();
        },
    };
    return Object.assign(api,require('./navigation').create(env,api,call,gallery,select),require('./workbench_actions').create(env,api));
};
