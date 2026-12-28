// Logical points; the host already accounts for DPI. All rows share one measured viewport.
exports.measure = function (width, height) {
    const w=Math.max(160,width), h=Math.max(280,height);
    const toolbar=48, readout=42, film=92, footer=43;
    const stageHeight=Math.max(64,h-toolbar-readout-film-footer);
    return {
        width:w,height:h,compact:w<660,thumbnailCount:Math.max(2,Math.min(8,Math.floor((w-64)/104))),
        stage:{x:14,y:toolbar,width:w-28,height:stageHeight},
        readout:{y:toolbar+stageHeight,height:readout},
        film:{y:h-footer-film,height:film},footer:{y:h-footer,height:footer},
    };
};
