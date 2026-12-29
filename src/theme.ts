// SPDX-License-Identifier: GPL-3.0-or-later
export interface ThemeDef {
  id: string;
  name: string;
  dot: string;
  hint: string;
}

export const THEMES: ThemeDef[] = [
  { id: 'esmeralda', name: 'Esmeralda', dot: 'linear-gradient(135deg,#1b7a66,#0c3230)', hint: 'Verde institucional (predeterminado)' },
  { id: 'oceano', name: 'Océano', dot: 'linear-gradient(135deg,#2b7bb9,#0b2545)', hint: 'Azul profundo' },
  { id: 'atardecer', name: 'Atardecer', dot: 'linear-gradient(135deg,#c0673f,#3b1d2a)', hint: 'Terracota y ciruela' },
  { id: 'uva', name: 'Uva', dot: 'linear-gradient(135deg,#8060c4,#2a1b45)', hint: 'Violeta sereno' },
  { id: 'grafito', name: 'Grafito', dot: 'linear-gradient(135deg,#2e8f7e,#0a0f14)', hint: 'Modo oscuro' },
  { id: 'contraste', name: 'Alto contraste', dot: 'linear-gradient(135deg,#ffd400 50%,#000 50%)', hint: 'Accesibilidad visual' },
];

const KEY = 'aulamx_theme';

export function getStoredTheme(): string {
  try {
    const t = localStorage.getItem(KEY);
    if (t && THEMES.some((x) => x.id === t)) return t;
  } catch {
    // sin almacenamiento
  }
  return 'esmeralda';
}

export function applyTheme(id: string) {
  const theme = THEMES.some((t) => t.id === id) ? id : 'esmeralda';
  document.documentElement.dataset.theme = theme;
  try {
    localStorage.setItem(KEY, theme);
  } catch {
    // sin almacenamiento
  }
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) {
    meta.setAttribute('content', theme === 'grafito' || theme === 'contraste' ? '#0a0f14' : theme === 'oceano' ? '#0b2545' : theme === 'uva' ? '#2a1b45' : theme === 'atardecer' ? '#3b1d2a' : '#0c3230');
  }
}
