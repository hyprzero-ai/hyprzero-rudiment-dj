const Scope = (() => {
  const cueColors = ['#e5d2a3','#e9a777','#a7b8ee','#b7c788'];
  const faces = [];
  for (let m=0;m<=12;m++) {
    faces[m]=[];
    for (let h=0;h<=12;h++) {
      const middle=m/12, high=h/12, low=Math.max(0,1-middle-high);
      const rgb=[low*221+middle*235+high*255,low*76+middle*47+high*207,low*27+middle*139+high*97];
      const tint = (factor,light) => 'rgb('+rgb.map(c=>Math.min(255,Math.round(c*factor+light))).join(',')+')';
      faces[m][h]=[tint(.56,0),tint(1,8)];
    }
  }

  function surface(canvas) {
    const w=canvas.clientWidth, h=canvas.clientHeight;
    const scale=Math.min(2,window.devicePixelRatio || 1);
    if (canvas.width!==Math.round(w*scale) || canvas.height!==Math.round(h*scale)) {
      canvas.width=Math.round(w*scale); canvas.height=Math.round(h*scale);
    }
    const c=canvas.getContext('2d'); c.setTransform(scale,0,0,scale,0,0);
    return {c,w,h};
  }
  function paint(c,w,top,bottom,track,start,end) {
    const step=(end-start)/w, peaks=track.peaks;
    const level=Sound.clamp(Math.floor(Math.log2(Math.max(1,peaks.hz*step))),0,peaks.levels.length-1);
    const bands=peaks.levels[level], hz=peaks.hz/2**level;
    const center=(top+bottom)/2, amp=(bottom-top)*.43;
    c.fillStyle='#35382e'; c.fillRect(0,center,w,.65);
    for(let x=0;x<w;x++) {
      const from=start+x*step, to=from+step;
      const first=Math.max(0,Math.floor(from*hz));
      const last=Math.min(bands[0].length,Math.ceil(to*hz));
      let min=Infinity,max=-Infinity,energy=0,lowEnergy=0,midEnergy=0,highEnergy=0,frames=0;
      for(let i=first;i<last;i++) {
        const duration=bands[6][i]/peaks.sampleRate;
        const left=i/hz, overlap=Math.max(0,Math.min(to,left+duration)-Math.max(from,left));
        if(overlap<=1e-7) continue;
        const weight=overlap/duration;
        min=Math.min(min,bands[0][i]);max=Math.max(max,bands[1][i]);
        energy+=bands[2][i]*weight;lowEnergy+=bands[3][i]*weight;
        midEnergy+=bands[4][i]*weight;highEnergy+=bands[5][i]*weight;
        frames+=bands[6][i]*weight;
      }
      if(!frames) continue;
      const peak=Math.min(1,Math.max(Math.abs(min),Math.abs(max)));
      const rms=Math.min(peak,Math.sqrt(energy/frames));
      const low=Math.sqrt(lowEnergy/frames), mid=Math.sqrt(midEnergy/frames)*2.1;
      const high=Math.sqrt(highEnergy/frames)*5, sum=low+mid+high+1e-8;
      const colors=faces[Math.round(mid/sum*12)][Math.round(high/sum*12)];
      const peakTop=Math.round(center-peak*amp),peakBottom=Math.round(center+peak*amp);
      c.fillStyle=colors[0];c.fillRect(x,peakTop,1,Math.max(1,peakBottom-peakTop));
      if(rms>0) {
        const rmsTop=Math.max(peakTop,Math.round(center-rms*amp));
        const rmsBottom=Math.min(peakBottom,Math.round(center+rms*amp));
        c.fillStyle=colors[1];c.fillRect(x,rmsTop,1,Math.max(1,rmsBottom-rmsTop));
      }
    }
  }
  function view(deck,pos) {
    const seconds=deck.zoom*60/(deck.track.bpm || 120);
    return {left:pos-seconds*.42,right:pos+seconds*.58,seconds};
  }
  function detail(deck,pos) {
    const {c,w,h}=surface(deck.detail); if(!w || !h) return;
    const track=deck.track, v=view(deck,pos), xAt=t=>(t-v.left)/v.seconds*w;
    c.fillStyle='#111411'; c.fillRect(0,0,w,h);
    const head=xAt(pos);
    c.fillStyle='#151814'; c.fillRect(0,18,head,h-18);
    c.font='9px Menlo, Consolas, monospace'; c.textBaseline='middle';
    if(track.bpm) {
      const step=60/track.bpm;
      for(let b=Math.max(0,Math.ceil(v.left/step));b*step<v.right;b++) {
        const x=Math.round(xAt(b*step))+.5, down=b%4===0;
        c.fillStyle=down?'#42473b':'#292e27'; c.fillRect(x,18,down?1.1:.7,h-18);
        c.fillStyle=down?'#b6bbab':'#6d7468';
        if(down || w/deck.zoom>37) c.fillText((Math.floor(b/4)+1)+'.'+(b%4+1),x+3,10);
      }
    }
    paint(c,w,24,h-8,track,v.left,v.right);
    if(deck.loop) {
      const from=xAt(deck.loop.from),to=xAt(deck.loop.to);
      const a=Sound.clamp(from,0,w),b=Sound.clamp(to,0,w);
      c.fillStyle='rgba(0,0,0,.62)';c.fillRect(0,18,a,h-18);c.fillRect(b,18,w-b,h-18);
      c.fillStyle='#b8d176';c.fillRect(a,18,Math.max(0,b-a),3);
      if(from>=0 && from<w) c.fillRect(Math.round(from),18,2,h-18);
      if(to>=0 && to<w) c.fillRect(Math.round(to)-1,18,2,h-18);
    }
    deck.cues.forEach((s,i)=>{
      if(s===null) return;
      const x=xAt(s); if(x<0 || x>w) return;
      c.fillStyle=cueColors[i]; c.fillRect(x,20,1,h-23); c.fillRect(x,20,15,11);
      c.fillStyle='#141611'; c.fillText(String(i+1),x+3,25.5);
    });
    c.fillStyle='#eff1df'; c.fillRect(Math.round(head),17,1,h-17);
    c.beginPath(); c.moveTo(head-4,15); c.lineTo(head+4,15); c.lineTo(head,21); c.closePath(); c.fill();
  }
  function overview(deck,pos) {
    const {c,w,h}=surface(deck.overview); if(!w || !h) return;
    const track=deck.track, v=view(deck,pos);
    if(!deck.overviewImage || deck.overviewImage.width!==w || deck.overviewImage.height!==h) {
      const image=document.createElement('canvas'); image.width=w; image.height=h;
      const ctx=image.getContext('2d'); ctx.fillStyle='#171916'; ctx.fillRect(0,0,w,h);
      paint(ctx,w,4,h-1,track,0,track.length); deck.overviewImage=image;
    }
    c.drawImage(deck.overviewImage,0,0,w,h);
    if(deck.loop) {
      const a=Sound.clamp(deck.loop.from/track.length*w,0,w),b=Sound.clamp(deck.loop.to/track.length*w,0,w);
      c.fillStyle='rgba(0,0,0,.6)';c.fillRect(0,0,a,h);c.fillRect(b,0,w-b,h);
      c.fillStyle='#b8d176';c.fillRect(a,0,Math.max(1,b-a),2);
      c.fillRect(Math.round(a),0,1,h);c.fillRect(Math.round(b),0,1,h);
    }
    const left=Sound.clamp(v.left/track.length*w,0,w), right=Sound.clamp(v.right/track.length*w,0,w);
    c.fillStyle='rgba(8,10,8,.33)'; c.fillRect(0,0,left,h); c.fillRect(right,0,w-right,h);
    c.strokeStyle='#d7dcbe'; c.strokeRect(left+.5,.5,Math.max(1,right-left-1),h-1);
    for(let i=0;i<deck.cues.length;i++) {
      if(deck.cues[i]===null) continue;
      const x=deck.cues[i]/track.length*w;
      c.fillStyle=cueColors[i]; c.beginPath(); c.moveTo(x,0); c.lineTo(x+5,0); c.lineTo(x,6); c.closePath(); c.fill();
    }
    c.fillStyle='#fffbe4'; c.fillRect(pos/track.length*w,0,1,h);
  }
  const buffers=new WeakMap();
  function level(node) {
    let rms=0;
    if(node) {
      if(!buffers.has(node)) buffers.set(node,new Float32Array(node.fftSize));
      const data=buffers.get(node); node.getFloatTimeDomainData(data);
      for(const v of data) rms+=v*v;
      rms=Math.sqrt(rms/data.length);
    }
    return rms>0?20*Math.log10(rms):-100;
  }
  function meter(canvas,node,vertical) {
    const {c,w,h}=surface(canvas); if(w<1 || h<1) return;
    const n=vertical?27:19, db=level(node);
    const count=Math.round(Sound.clamp((db+54)/54,0,1)*n);
    c.clearRect(0,0,w,h);
    for(let i=0;i<n;i++) {
      const lit=i<count;
      c.fillStyle=i/n>.9?(lit?'#f58e63':'#50372c'):i/n>.72?(lit?'#ebcd84':'#48432d'):(lit?'#bdd591':'#374335');
      if(vertical) c.fillRect(0,h-(i+1)*h/n,w,Math.max(1,h/n-1.2));
      else c.fillRect(i*w/n,1,Math.max(1,w/n-1),h-2);
    }
  }
  return {detail,overview,view,meter,level,cueColors};
})();
