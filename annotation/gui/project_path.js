// Lexical identity for host routing and persisted preferences. Core project.resolve
// remains authoritative for filesystem canonicalization and symlink identity.
exports.key=value=>String(value||'').replace(/^\\\\\?\\UNC\\/i,'//').replace(/^\\\\\?\\/,'').replace(/\\/g,'/').replace(/\/+$/,'').replace(/^([A-Z]):/,(_,drive)=>drive.toLowerCase()+':');
exports.equal=(a,b)=>exports.key(a)===exports.key(b);
