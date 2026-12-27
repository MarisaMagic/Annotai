const plugin = require('@opencode/plugin');
const viewport = require('./viewport');

module.exports = plugin.defineWindow((ctx) => {
    const env = {
        Images: ctx.GetService('Images'),
        Dialog: ctx.GetService('Dialog'), Layout: ctx.GetService('Layout'), I18n: ctx.GetService('I18n'),
        changed: ctx.CreateSignal(),
        state: { phase: 'empty', density: 32, gesture: { phase: 'idle' }, transform: { mode: 'fit' }, pointer: null, key: '' },
    };
    ctx.AddPanel({
        id: 'main', title: env.I18n.T('title'), description: env.I18n.T('description'),
        icon: 'photo', width: 720, pane: 'side',
        render: (view, props) => require('./panel').render(env, view, props),
    });
    ctx.AddCommand({
        id: 'open', title: env.I18n.T('openPanel'), requiresSession: true,
        run: () => env.Layout.OpenPanel('main'),
    });
    ctx.AddMcpTool({
        name: 'probe', description: 'Read-only Annotai native viewport feasibility status. No image bytes, file access, inference, or annotation writes. All displayed boxes are synthetic probes.',
        inputSchema: { type: 'object', properties: {}, additionalProperties: false },
        call() {
            const state = env.state;
            const image = state.phase === 'image' ? env.Images.State(state.image) : null;
            const readout = viewport.readout(state, image || { status: 'empty' }, env.bounds);
            return {
                kind: 'probe', readOnly: true, phase: state.phase,
                image,
                geometry: readout.geometry,
                pointer: readout.pointer, lastKey: state.key, transform: readout.transform,
                limits: { canvasOperations: 2048, canvasComplexity: 16384, imageReadBytes: 33554432, decodedMaxSide: 4096, mcpTimeoutSeconds: 30 },
            };
        },
    });
    ctx.FocusChanged.Connect(() => { env.state.gesture = { phase: 'idle' }; });
    ctx.Disposing.Connect(() => { if (env.state.phase === 'image') env.Images.Release(env.state.image); });
});
