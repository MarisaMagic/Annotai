// Deliberately separate from the GUI's trusted Human invocation.
let sequence = 0;
const id = () => 'agent-' + Date.now().toString(36) + '-' + (++sequence).toString(36) + '-' + Math.random().toString(36).slice(2);
exports.noAuthority = function walk(value) {
    if (!value || typeof value !== 'object') return;
    for (const key of Object.keys(value)) {
        if (['actor','protected','command','program','args'].includes(key)) throw new Error('Authority fields are not accepted by Agent tools.');
        walk(value[key]);
    }
};
exports.spec = (program, operation, payload, projectId, requestId) => {
    if (!/^(?:[A-Za-z]:[\\/]|\/)/.test(program || '')) throw new Error('Controlled absolute --annotai-core required.');
    const hasProject = projectId !== undefined && projectId !== null;
    if (hasProject && (typeof projectId !== 'string' || !projectId.trim() || projectId.length > 4096 || /[\x00-\x1f]/.test(projectId))) {
        throw new Error('Project ID must be a nonempty string when supplied.');
    }
    exports.noAuthority(payload);
    const stdin = JSON.stringify({ version: 1, request_id: requestId, operation, ...(hasProject ? { project_id: projectId } : {}), payload });
    if (stdin.length > 250000) throw new Error('Agent request exceeds transport budget.');
    return { program, args: [], stdin, timeout: 20 };
};
exports.create = (Process, program) => ({
    async call(operation, payload, projectId) {
        const requestId = id();
        const output = await Process.RunAsync(exports.spec(program, operation, payload, projectId, requestId));
        if (output.timedOut || output.error) throw new Error('Core outcome unknown. Query submission ID before retrying the exact same request; never invent a new ID for a timeout.');
        if (!output.stdout || output.stdout.length > 2000000) throw new Error('Core response unavailable or exceeds 2 MB. Outcome may be unknown; query submission before retry.');
        const response = JSON.parse(output.stdout);
        if (response.request_id !== requestId || response.version !== 1) throw new Error('Core response identity mismatch.');
        if (!response.ok) throw new Error(response.error.code + ': ' + response.error.message);
        if (!output.ok) throw new Error('Core process failed.');
        if (projectId !== undefined && projectId !== null && response.result.project_id !== projectId) throw new Error('Core project identity mismatch.');
        return response.result;
    },
});
