// Only transfer the selected design. The web restore command must reject this
// file instead of treating missing browser libraries as empty libraries.
export function projectFile({ name, date, favorite, layout, tools }) {
  const file = JSON.stringify({
    format: 'makerworkbox/project/1',
    project: { name, date, favorite, layout, tools },
  });
  if (new TextEncoder().encode(file).length > 16 * 1024 * 1024)
    throw Error('This project exceeds the 16 MB desktop import limit.');
  return file;
}
