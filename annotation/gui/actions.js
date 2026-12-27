const model = require('./project_state');
const bridge = require('./bridge');
const interaction = require('./interaction');

exports.create = function (env) {
    const fire = () => env.changed.Fire();
    const state = () => env.state;
    const identity = () => model.identity(state());
    const current = id => state().lifecycle!=='disposed' && model.matches(identity(), id);
    const project = () => state().project.info;
    const location = () => ({ workspace_root: project().workspace_root, management_directory: project().management_directory });
    const call = (op, payload, info = project()) => env.bridge.call(op, { workspace_root: info.workspace_root, management_directory: info.management_directory, ...payload }, info.project_id);
    const message = error => { state().message = String(error.message || error); fire(); };
    const blocked = () => model.saveBlocked(state().save);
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
    async function gallery(cursor = null, external = false) {
        if (blocked() && !external) return;
        const projectState=state().project;
        const request={phase:'loading',cursor};
        state().galleryRequest=request;
        const active=()=>state().project===projectState && state().galleryRequest===request && state().lifecycle!=='disposed';
        let result;
        try { result = await call('images.list',{ cursor, limit: 8 }); }
        catch (error) { if (active()) { state().galleryRequest={phase:'error',message:String(error.message)}; message(error); } return; }
        if (!active()) return;
        state().gallery = result.images; state().cursor = result.next_cursor;
        state().galleryCursor = cursor; state().revision = Math.max(state().revision,result.revision);
        env.thumbnails.clear(); state().thumbnails={};
        for(const record of result.images) state().thumbnails[record.image_id]={phase:record.status==='ready'?'loading':'unavailable'};
        fire();
        // Serial bounded loads keep fast navigation from starting a whole page of abandoned decodes.
        for (const record of result.images) {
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
    }
    async function select(record) {
        if (blocked()) { message('Resolve the pending save (Retry or Cancel draft) before switching images.'); return; }
        model.touch(state());
        state().generation++; const id = { ...identity(), image_id: record.image_id, content_version: record.content_version };
        state().save={phase:'idle'};
        state().externalUpdate=null;
        state().pendingRefresh=null;
        state().sourceUpdate=null;
        state().sourceRevision=0;
        env.selected.clear(); state().interaction = { phase: 'idle' }; state().transform = { mode: 'fit' }; state().pointer = null;
        state().image = { phase: 'loading', record }; state().history = []; fire();
        if (record.status !== 'ready') { state().image = { phase: 'error', record, message: record.reason || 'Source unavailable' }; fire(); return; }
        try {
            const preview = await call('images.preview',{ image_id: record.image_id, content_version: record.content_version });
            if (!current(id)) return;
            const handle = env.Images.FromEncoded(new Uint8Array(preview.encoded));
            if (!handle) throw new Error('Host refused preview image.');
            env.selected.put(record.image_id,handle,preview.width*preview.height*4);
            state().image = { phase: 'loading', record, preview: { width: preview.width, height: preview.height }, handle, objects: [] };
            fire(); await refreshObjects(id);
            if (current(id)) { state().image={...state().image,phase:'ready'}; fire(); await settle(); }
        } catch (error) { if (current(id)) { state().image = { phase: 'error', record, message: String(error.message) }; fire(); } }
    }
    async function open(create) {
        if (blocked()) { message('Resolve pending save before changing project.'); return; }
        const valid=viewRequest('open');
        const root = await env.Dialog.PromptAsync({ title: create ? 'Initialize annotation project — existing image directory' : 'Open annotation project — image directory', initial: env.Composer.Directory() });
        if (!root || !valid()) return;
        const management = await env.Dialog.PromptAsync({ title: 'Management directory (blank = .annotai; absolute alternate allowed)', initial: '' });
        if (management === null || management === undefined || !valid()) return;
        model.touch(state());
        state().generation++; const generation = state().generation;
        env.selected.clear(); env.thumbnails.clear(); state().project = { phase: 'loading' }; state().image = { phase: 'empty' }; state().gallery = []; state().categories = []; state().history = []; state().save = { phase: 'idle' }; state().externalUpdate=null; state().sourceUpdate=null; state().sourceRevision=0; state().pendingRefresh=null; fire();
        try {
            const info = await env.bridge.call(create ? 'project.create' : 'project.open', { workspace_root: root, management_directory: management || null });
            if (generation !== state().generation) return;
            state().project = { phase: 'ready', info, key: [info.workspace_root,info.management_directory,info.project_id].join('|') };
            state().revision = info.revision; state().message = 'Project opened. Editing is not a review/quality assertion.'; fire();
            await categories(); if (generation === state().generation) await gallery();
        } catch (error) { if (generation === state().generation) { state().project = { phase: 'error', message: String(error.message) }; fire(); } }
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
            state().message = successful ? 'Saved revision ' + outcome.revision + (outcome.replayed ? ' (recorded outcome)' : '') : state().save.message;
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
        await reconcileSource();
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
        editView(change) { if(blocked())return; model.touch(state());state().interaction={phase:'idle',selected:state().interaction.selected};state().pointer=null;change();fire();return settle(); },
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
            await Promise.all([update, gallery(state().galleryCursor, true)]);
        },
        async refreshImage(id) {
            if(!current(id) || state().image.phase!=='ready' || blocked() || state().sourceUpdate || state().interaction.phase!=='idle')return;
            const valid=viewRequest('objects');
            try{await refreshObjects(id,valid);}catch(error){if(valid())message(error);}
        },
        async indexPaths() {
            if (blocked()) { message('Resolve pending save before indexing.'); return; }
            const id=identity();
            const text=await env.Dialog.PromptAsync({title:'Explicit image paths — one per line, maximum 200',placeholder:'D:/authorized/image.jpg'});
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
            if (blocked()) { message('Resolve pending save before indexing.'); return; }
            const id = identity();
            const paths = await env.Workspace.PickFileAsync({ title: 'Explicit images — maximum 200 per batch', multiple: true, extensions: ['jpg','jpeg','png'] });
            if (!paths || !current(id) || blocked()) return;
            await api.indexBatch(paths,id);
        },
        async history() {
            if (state().image.phase !== 'ready' || blocked() || state().interaction.phase!=='idle') return;
            const id = identity();
            const valid=viewRequest('history');
            try { const result = await pages('annotations.history','history',{ image_id: id.image_id },2000,valid); if (result && valid()) { state().history = result.values.slice().reverse(); fire(); } } catch (error) { if (valid()) message(error); }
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
                await Promise.all([reconcileSource(), gallery(state().galleryCursor, true)]);
                return;
            }
            const id=identity();
            const valid=viewRequest('manualRefresh');
            try { await categories(valid); if(!valid())return; if(state().image.phase==='ready')await refreshObjects(id,valid); if(!valid())return; await gallery(state().galleryCursor); }
            catch(error){if(valid())message(error);}
        },
        async export() {
            if (blocked() || state().interaction.phase !== 'idle') { message('Finish or cancel the draft before exporting saved annotations.'); return; }
            if (!state().gallery.length) return;
            const id = identity(); const info = { ...project() }; const image_ids = state().gallery.map(i => i.image_id);
            const destination = await env.Dialog.PromptAsync({ title: 'Export these ' + image_ids.length + ' visible images to a NEW directory (no overwrite)', placeholder: 'D:/exports/new-subset' });
            if (!destination || !current(id) || blocked() || state().interaction.phase!=='idle') return;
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
            if(type==='down')model.touch(state());
            const r = state().image.record;
            state().pointer = { x: event.x, y: event.y, width: env.bounds.width, height: env.bounds.height };
            const result = interaction.step(state().interaction,{ ...event, type: event.cancelled ? 'cancel' : type, tool: event.button === 'middle' ? 'pan' : state().tool },{ width:r.raw_width,height:r.raw_height,category:state().category,objects:state().image.objects,transform });
            state().interaction = result.state;
            if (type === 'down') env.Layout.Focus('annotai-viewport');
            for (const effect of result.effects) { if (effect.type === 'transform') state().transform = { mode:'free',...effect.transform }; if (effect.type === 'submit') submit(effect.operations); }
            fire();
            if(state().interaction.phase==='idle')settle();
        },
        deleteSelected() { const o = state().image.objects && state().image.objects.find(o => o.object_id === state().interaction.selected); if (o) submit([{op:'delete',object_id:o.object_id,expected_version:o.version}]); },
        classSelected() { const o = state().image.objects && state().image.objects.find(o => o.object_id === state().interaction.selected); if (o && state().category) submit([{op:'update',object_id:o.object_id,expected_version:o.version,category_id:state().category,bbox:o.bbox}]); },
        key(event) {
            state().lastKey=event.keyName;
            if (env.Composer.Focused()) return;
            if (event.keyName === 'Escape') { api.cancel(); return; }
            if(blocked())return;
            if (event.keyName === 'Delete') api.deleteSelected();
            if (event.keyName === 'Home') api.editView(()=>{state().transform = { mode: 'fit' };});
            if (event.keyName === 'ArrowLeft' || event.keyName === 'ArrowRight') {
                const i = state().gallery.findIndex(r => r.image_id === identity().image_id);
                const record = state().gallery[i+(event.keyName === 'ArrowRight' ? 1 : -1)]; if (record) select(record);
            }
            fire();
        },
    };
    return api;
};
