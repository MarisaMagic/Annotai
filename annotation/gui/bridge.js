let sequence = 0;
exports.id = () => 'gui-' + Date.now().toString(36) + '-' + (++sequence).toString(36) + '-' + Math.random().toString(36).slice(2);
exports.spec = function (program, operation, payload, projectId, requestId) {
    if (!/^(?:[A-Za-z]:[\\/]|\/)/.test(program || '')) throw new Error('Launch with the controlled absolute --annotai-core path.');
    if ('actor' in payload || 'protected' in payload) throw new Error('Actor is fixed by the GUI bridge, not payload.');
    const stdin = JSON.stringify({ version: 1, request_id: requestId, operation, ...(projectId ? { project_id: projectId } : {}), payload });
    if (stdin.length > 250000) throw new Error('GUI request exceeds the bounded transport budget.');
    return { program, args: ['--actor','human'], stdin, timeout: 30 };
};
exports.create = (Process, program) => ({
    async call(operation, payload, projectId) {
        const requestId = exports.id();
        const output = await Process.RunAsync(exports.spec(program, operation, payload, projectId, requestId));
        if (output.timedOut || output.error) throw new Error('Core process outcome unknown; retry queries the saved submission first.');
        if (!output.stdout || output.stdout.length > 2000000) throw new Error('Core response unavailable or exceeds 2 MB GUI response cap.');
        const response = JSON.parse(output.stdout);
        if (response.request_id !== requestId || response.version !== 1) throw new Error('Core response identity mismatch.');
        if (!response.ok) throw new Error(response.error.code + ': ' + response.error.message);
        if (!output.ok) throw new Error('Core process failed.');
        if (projectId && response.result.project_id !== projectId) throw new Error('Core project identity mismatch.');
        return response.result;
    },
});
