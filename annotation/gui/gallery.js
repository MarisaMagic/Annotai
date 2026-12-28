// Visible-window ownership and a strict decoded-byte cap. No retained base64 originals.
exports.thumbnailState = (entry, cached, decoded) => {
    if(cached) return decoded.status==='failed' ? 'Error' : decoded.status==='loaded' ? 'ready' : 'Loading';
    if(!entry)return 'Unavailable';
    return entry.phase==='loading'?'Loading':entry.phase==='ready'?'Evicted':entry.phase==='error'?'Error':'Unavailable';
};
exports.cache = function (limit, release) {
    const entries = new Map();
    let bytes = 0;
    function remove(key) {
        const old = entries.get(key); if (!old) return;
        entries.delete(key); bytes -= old.bytes;
        if (!Array.from(entries.values()).some(v => v.handle === old.handle)) release(old.handle);
    }
    return {
        get: key => entries.get(key), bytes: () => bytes,
        put(key, handle, size, metadata) {
            if (size > limit) throw new Error('Visible image exceeds cache budget.');
            const old = entries.get(key);
            if (old && old.handle === handle) {
                if (bytes-old.bytes+size > limit) throw new Error('Visible image exceeds cache budget.');
                bytes += size-old.bytes; old.bytes = size; return;
            }
            remove(key);
            while ((bytes+size > limit || entries.size >= 8) && entries.size) remove(entries.keys().next().value);
            entries.set(key,{ handle, bytes: size, ...metadata }); bytes += size;
        },
        drop: remove,
        retain(keys) { for (const key of entries.keys()) if (!keys.includes(key)) remove(key); },
        clear() { for (const key of entries.keys()) remove(key); },
    };
};
