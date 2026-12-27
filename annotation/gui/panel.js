const ui = require('@opencode/ui');
const viewport = require('./viewport');

async function open(env) {
    const path = await env.Dialog.PromptAsync({ title: env.I18n.T('choose'), placeholder: 'images/example.jpg' });
    if (!path) return;
    const image = env.Images.LoadWorkspace(path, { maxSize: 4096 });
    if (!image) { env.state.error = env.I18n.T('unavailable'); env.changed.Fire(); return; }
    // LoadWorkspace shares handles for identical sources, so reopening must not release itself.
    if (env.state.phase === 'image' && env.state.image !== image) env.Images.Release(env.state.image);
    env.state = { phase: 'image', image, path, density: env.state.density, gesture: { phase: 'idle' }, transform: { mode: 'fit' }, pointer: null, key: '' };
    env.changed.Fire();
}

exports.render = function (env, view, props) {
    const state = env.state;
    const imageState = state.phase === 'image' ? env.Images.State(state.image) : { status: 'empty' };
    const bounds = { width: Math.max(1, props.width - 24), height: Math.max(80, props.height - 180) };
    // A resize changes the pointer's local origin. Wait for a new local pointer sample.
    if (env.bounds && (env.bounds.width !== bounds.width || env.bounds.height !== bounds.height)) {
        state.pointer = null;
        state.gesture = { phase: 'idle' };
    }
    env.bounds = bounds;
    const readout = viewport.readout(state, imageState, bounds);
    return view.Memo('annotation', [env.changed.Version(), imageState.status, imageState.width, imageState.height, props.width, props.height, view.dark, env.I18n.Locale().id].join(':'), () => {
        const width = bounds.width;
        const height = bounds.height;
        const iw = readout.width;
        const ih = readout.height;
        const transform = readout.transform;
        const ready = imageState.status === 'loaded';
        function zoom(factor, x, y) { if (!ready) return; state.transform = { mode: 'free', ...viewport.zoom(transform, factor, x, y) }; env.changed.Fire(); }
        function pointer(event) {
            if (!ready) return;
            state.pointer = { x: event.x, y: event.y, width, height };
            if (event.kind === 'pointer-down') {
                state.gesture = { phase: 'panning', x: event.x, y: event.y, transform };
                env.Layout.Focus('annotai-viewport');
            }
            if (event.kind === 'pointer-move' && state.gesture.phase === 'panning') {
                state.transform = { mode: 'free', ...viewport.pan(state.gesture.transform, event.x - state.gesture.x, event.y - state.gesture.y) };
            }
            if (event.kind === 'pointer-up') state.gesture = { phase: 'idle' };
            env.changed.Fire();
        }
        const boxes = ready ? viewport.probes(iw, ih, readout.geometry.count) : [];
        const shapes = boxes.map(box => ({ kind: 'rect', rect: [transform.x + box.x * transform.scale, transform.y + box.y * transform.scale, box.width * transform.scale, box.height * transform.scale], stroke: 'accent', strokeWidth: 1.5 }));
        const labels = boxes.map((box, index) => ui.text(box.label, { key: 'probe-' + index, size: 10, color: 'text-strong', pin: { left: transform.x + box.x * transform.scale + 2, top: transform.y + box.y * transform.scale + 2 } }));
        const button = (text, key, onPress) => ui.button({ text, key, size: 'small', onPress });
        return ui.col({ w: 'full', h: 'full', pad: 12, gap: 8, fill: 'bg-base' }, [
            ui.text(env.I18n.T('warning'), { color: 'status-warning', size: 12 }),
            ui.row({ gap: 6, wrap: true }, [
                button(env.I18n.T('choose'), 'annotai-open', () => open(env)),
                button(env.I18n.T('fit'), 'annotai-fit', () => { state.transform = { mode: 'fit' }; env.changed.Fire(); }),
                button('1:1', 'annotai-actual', () => { if (!ready) return; state.transform = { mode: 'free', scale: 1, x: (width - iw) / 2, y: (height - ih) / 2 }; env.changed.Fire(); }),
                button('−', 'annotai-minus', () => zoom(0.8, width / 2, height / 2)),
                button('+', 'annotai-plus', () => zoom(1.25, width / 2, height / 2)),
                button('probe ' + state.density, 'annotai-dense', () => { state.density = state.density === 32 ? 256 : 32; env.changed.Fire(); }),
            ]),
            ui.text(state.error || (state.phase === 'image' ? state.path + ' · ' + imageState.status + (ready ? ' · ' + iw + '×' + ih + ' · ' + Math.round(transform.scale * 100) + '%' : ' · —') : env.I18n.T('empty')), { size: 12, color: 'text-weak', truncate: true }),
            ui.frame({ key: 'annotai-viewport', w: width, h: height, clip: true, focusable: true, fill: 'surface-1', keys: ['Home','ArrowLeft','ArrowRight','ArrowUp','ArrowDown'], onKey(event) {
                if (!ready) return;
                state.key = event.keyName;
                if (event.keyName === 'Home') state.transform = { mode: 'fit' };
                else state.transform = { mode: 'free', ...viewport.pan(transform, event.keyName === 'ArrowLeft' ? -20 : event.keyName === 'ArrowRight' ? 20 : 0, event.keyName === 'ArrowUp' ? -20 : event.keyName === 'ArrowDown' ? 20 : 0) };
                env.changed.Fire();
            } }, [
                ready ? ui.surface({ image: state.image, w: iw * transform.scale, h: ih * transform.scale, pin: { left: transform.x, top: transform.y }, fit: 'fill', label: env.I18n.T('image') }) : ui.text(imageState.error || env.I18n.T('empty'), { pad: 16 }),
                ui.canvas({ key: 'annotai-probe-canvas', w: width, h: height, pin: { left: 0, top: 0 }, viewBox: [width, height], shapes, label: 'probe overlay', onPointerDown: pointer, onPointerMove: pointer, onPointerUp: pointer, onScroll(event) { zoom(event.dy > 0 ? 0.9 : 1.1, event.x, event.y); } }, labels),
            ]),
            ui.text('probe pointer (decoded px): ' + (readout.pointer ? readout.pointer.x.toFixed(2) + ', ' + readout.pointer.y.toFixed(2) + ' · inside=' + readout.pointer.inside : '—') + ' · key=' + state.key, { size: 12, color: 'text-weak', help: env.I18n.T('help') }),
            ui.text(env.I18n.T('limits'), { size: 11, color: 'text-weak', wrap: true }),
        ]);
    });
};
