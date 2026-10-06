import {
  attachRelayVideo,
  createWasmPlayer,
  nativeLikelySupports,
  ensureWasm,
  spokenMessageForError,
} from './pkg/player.js';

const logEl = document.getElementById('log');
function log(msg) {
  logEl.textContent += msg + '\n';
  console.log(msg);
}

await ensureWasm();
log('wasm ready');

const mp4Url = './fixtures/sample-h264.mp4';
const mkvUrl = './fixtures/sample-h264.mkv';

document.getElementById('meta-mp4').textContent =
  'nativeLikelySupports(mp4) = ' + nativeLikelySupports(mp4Url);
document.getElementById('meta-mkv').textContent =
  'nativeLikelySupports(mkv) = ' + nativeLikelySupports(mkvUrl);

let mp4Player = null;
let mkvPlayer = null;

document.getElementById('play-mp4').onclick = async () => {
  const stage = document.getElementById('stage-mp4');
  stage.innerHTML = '';
  if (mp4Player) mp4Player.destroy();
  mp4Player = await attachRelayVideo(stage, mp4Url, { autoPlay: true, controls: true });
  log('MP4 engine=' + mp4Player.engine);
  await mp4Player.play();
};

document.getElementById('play-mkv').onclick = async () => {
  const stage = document.getElementById('stage-mkv');
  stage.innerHTML = '';
  if (mkvPlayer) mkvPlayer.destroy();
  try {
    mkvPlayer = await createWasmPlayer(stage, mkvUrl, {
      autoPlay: true,
      onStatus: (m) => {
        if (m) log('status: ' + m);
      },
      onError: (e) => log('mkv error: ' + spokenMessageForError(e)),
      onEnded: () => log('mkv ended'),
      onTimeUpdate: (t, d) => {
        document.getElementById('meta-mkv').textContent =
          'wasm t=' + t.toFixed(2) + ' / ' + d.toFixed(2);
      },
      onUnderrun: (e) =>
        log('mkv underrun: ' + spokenMessageForError(e) + ' — theater would fall back to mediaWeb'),
    });
    log('MKV engine=' + mkvPlayer.engine + ' duration=' + mkvPlayer.getDuration().toFixed(2));
    await mkvPlayer.play();
  } catch (e) {
    log('MKV failed: ' + spokenMessageForError(e));
    log('code=' + (e && e.code ? e.code : 'UNKNOWN'));
  }
};

document.getElementById('seek-mkv').onclick = () => {
  if (mkvPlayer) {
    mkvPlayer.seek(1.5);
    log('seek 1.5s');
    mkvPlayer.play();
  }
};
