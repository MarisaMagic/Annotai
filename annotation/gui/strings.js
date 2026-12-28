exports.text=function(env,key,values){
    // The native module loader loads JS, not JSON; catalogs are resolved by the host I18n service.
    return env.I18n?env.I18n.T(key,values):key;
};
