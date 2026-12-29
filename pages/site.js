const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;

// Pausing the film shows the game's own pause title.
const film = document.getElementById('film');
const video = film.querySelector('video');
const toggle = document.getElementById('toggle');
const mood = document.getElementById('mood');
function show(running, text) {
  film.classList.toggle('paused', !running);
  toggle.textContent = running ? 'Pause' : 'Resume';
  if (text) mood.textContent = text;
  if (running) video.play().catch(() => {});
  else video.pause();
}
toggle.hidden = false;
toggle.addEventListener('click', () => {
  const running = film.classList.contains('paused');
  show(running, running ? 'Contact. The Skarn did not wait politely.' : 'At ease. The Skarn are waiting politely.');
});
show(!calm);

// The second film only runs while it is on screen.
const strike = document.getElementById('strike');
const strikeToggle = document.getElementById('strike-toggle');
let wanted = !calm;
let visible = false;
function update() {
  strikeToggle.textContent = wanted ? 'Stop the film' : 'Play the film';
  if (wanted && visible) strike.play().catch(() => {});
  else strike.pause();
}
strikeToggle.hidden = false;
strikeToggle.addEventListener('click', () => { wanted = !wanted; update(); });
new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; update(); }, { threshold: 0.25 }).observe(strike);
update();

// A few of the bulletins that run along the bottom of the game.
const bulletins = [
  'Morale is up nine points since we stopped measuring it.',
  'Reminder: the Beacon is load-bearing. Please do not let anything eat it.',
  'All helmets are now one size. The size is large.',
  'Skarn ore powers nine homes in ten. The tenth home has asked questions.',
  'Citizens are asked to scream in an orderly fashion, alphabetically by surname.',
  'Weather today: ash, clearing to bugs.',
];
const line = document.getElementById('bulletin');
const next = document.getElementById('next-bulletin');
let at = 0;
next.hidden = false;
next.addEventListener('click', () => { at = (at + 1) % bulletins.length; line.textContent = bulletins[at]; });

for (const block of document.querySelectorAll('.code')) {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'copy';
  button.textContent = 'Copy';
  button.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(block.querySelector('code').textContent);
      button.textContent = 'Copied';
    } catch {
      button.textContent = 'Please select';
    }
    setTimeout(() => { button.textContent = 'Copy'; }, 1800);
  });
  block.append(button);
}
