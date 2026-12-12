// SPDX-License-Identifier: MIT
// The game the converter makes builds of, as the page, the worker and the player name it. The id is
// the converter's (games/technomage/game.toml) and the directory the browser stores the game in.
// `languages` are the releases archived on archive.org (abandonware), each at a fixed URL: the page
// downloads the medium and checks it before converting it. They must match the manifest (a test in
// rc-manifest checks every medium's size and SHA-256). The page fetches them through archive.org's
// /cors/ path, which sends CORS headers (/download/ does not) but ignores Range: files come whole,
// so they are streamed, never held in memory. A file inside an archive on archive.org is served on
// its own (`<item>/<archive>/<member>`, the "view contents" link), so nothing is unpacked here.
// `parts` are the further parts of a medium split into files (`.002`, …): downloaded after it
// and joined to it.
// `all` is every language in one package (the manifest's [multilang]): the media of `order`, the
// first (the language a new player starts in) with its supplements, the others alone. A language
// with a `base` (Dutch: from the PlayStation disc, as a CHD) has no PC release of its own: its
// package is the base language's release with it, started in it. Czech is an unofficial translation
// (`translator`): the web archive, which has it, sends no CORS headers, so this site serves a pack of
// its files, unchanged (tools/build-web makes it; without it platforms.json has `language-cs` off).
// `archived` is the file it is made of, which the converter reads too.
const IA = 'https://archive.org/cors/';

/* The German cover CD, whose plain executable runs the CDs whose own one is inside SecuROM. */
const COVER_EXE = { file: '2004-03.BIN', size: 845217072, url: `${IA}SF2004-03/2004-03.BIN`,
  sha256: 'c9db7f91ae3d7755b88f9921c0904ee9f335463c4dde700c779454bd918e8ed7' };

/* The English manual (the PlayStation version's, scanned), shown from the game's main menu in every
 * language without a manual of its own. The game runs without it (`optional`). */
const MANUAL = { file: 'TechnoMage-Manual-EN.pdf', size: 14943559, optional: true,
  url: `${IA}army-men-3-d-multi-6-en-es-fr-de-it-nl/Technomage%20-%20Return%20of%20Eternity%20%28en%29.pdf`,
  sha256: 'fffb6060609381b7e2d61d6658153459102e99b9c2ada84498b09f22e890aa19' };

export const GAMES = {
  technomage: {
    id: 'technomage',
    name: 'TechnoMage',
    full: 'TechnoMage: Return of Eternity (TechnoMage – Die Rückkehr der Ewigkeit)',
    stem: 'TechnoMage',
    size: '900 MiB',
    web: 'technomage',
    icon: 'technomage.svg',
    all: { size: '1.6 GiB', order: ['en', 'de', 'fr', 'it', 'es', 'nl', 'cs'] },
    languages: [
      { code: 'de', label: 'Deutsch', title: 'TechnoMage – Die Rückkehr der Ewigkeit', file: '2004-03.BIN',
        url: `${IA}SF2004-03/2004-03.BIN`, size: 845217072,
        sha256: 'c9db7f91ae3d7755b88f9921c0904ee9f335463c4dde700c779454bd918e8ed7',
        // The cover CD's image has 20 unreadable sound banks; they come from the retail CD
        // 1.00's cabinet, which archive.org serves out of its ISO (games/technomage/game.toml).
        supplements: [
          { file: 'TechnoMage-1.00-data1.hdr', size: 25875,
            url: `${IA}technomage-die-rueckkehr-der-ewigkeit-sunflowers-2000/TechnoMage.iso/data1.hdr`,
            sha256: '2fae071cf725561c667e5663976ffde96fef313e29846c3e92e71507cfb8899d' },
          { file: 'TechnoMage-1.00-data1.cab', size: 167969179,
            url: `${IA}technomage-die-rueckkehr-der-ewigkeit-sunflowers-2000/TechnoMage.iso/data1.cab`,
            sha256: 'a1c2ddb7cfbb92bfc1a17b71965a34031b4c5c3352066dfaf3e70cfac0d7cf1f' },
        ] },
      { code: 'en', flag: 'gb', label: 'English', title: 'TechnoMage: Return of Eternity', file: 'TECHNOMAGE.mdf',
        url: `${IA}TechnoMage_Return_of_Eternity_Europe/Disc.rar/TECHNOMAGE.mdf`, size: 840680064,
        sha256: '178a16bf56c4a2b65298be6202c25d8e0bf355b76018a7ab0d45da75e5786450',
        // Its executable is wrapped in SecuROM: the German cover CD's plain one runs the
        // English data (games/technomage/game.toml).
        supplements: [
          { file: '2004-03.BIN', size: 845217072, url: `${IA}SF2004-03/2004-03.BIN`,
            sha256: 'c9db7f91ae3d7755b88f9921c0904ee9f335463c4dde700c779454bd918e8ed7' },
          MANUAL,
        ] },
      // French, Italian and Spanish: like the English CD, with the cover CD's executable.
      { code: 'fr', label: 'Français', title: 'Technomage – En quête de l\'éternité', file: 'TECHNOMAGE.ISO',
        url: `${IA}technomage_pc-fr/TECHNOMAGE.ISO`, size: 732323840,
        sha256: '69d3d23341cab17970654f72b2d50d6a5ac30ce5ec91e0016c140df866d438df',
        supplements: [COVER_EXE, MANUAL] },
      { code: 'it', label: 'Italiano', title: 'TechnoMage – Ritorno dell\'eternità', file: 'tecnomage.img',
        url: `${IA}tecnomage/tecnomage.img`, size: 834701280,
        sha256: '0e7bf89c76917e16abeb42ba2802bf9b844266b746068b29df708019e8133e98',
        supplements: [COVER_EXE, MANUAL] },
      // A tar in two parts holding a 7z that holds the CD image: the page joins the parts, the
      // converter takes the image out.
      { code: 'es', label: 'Español', title: 'TechnoMage – El retorno de la Eternidad',
        file: 'TechnoMage_PC_CD_2000_ES.tar.001',
        url: `${IA}Videogame_hgftssa/TechnoMage_PC_CD_2000_ES.tar.001`, size: 367001600,
        sha256: 'a6d4f801d0203b6a93f5b4314da7f7b3caff3e4d1a5444443d31396dc6320da3',
        parts: [
          { file: 'TechnoMage_PC_CD_2000_ES.tar.002', size: 286791680,
            url: `${IA}Videogame_hgftssa/TechnoMage_PC_CD_2000_ES.tar.002`,
            sha256: '2a1816fc0ee8844cbf28815feb763bf2c3c7dffe6f862e9abf6d7a0cbe9d475d' },
        ],
        supplements: [COVER_EXE, MANUAL] },
      // Dutch: the PlayStation version's texts and speech, converted, with the English release.
      { code: 'nl', label: 'Nederlands', title: 'TechnoMage – De Terugkeer der Eeuwigheid', base: 'en',
        file: 'TechnoMage - De Terugkeer der Eeuwigheid (Netherlands).chd',
        url: `${IA}twisted-metal-4-usa/TechnoMage%20-%20De%20Terugkeer%20der%20Eeuwigheid%20%28Netherlands%29.chd`,
        size: 418168847, sha256: '88cf65867ca6d9c018947af4f46c288a3824e94d329e55033c5546d176a0d9ea' },
      { code: 'cs', flag: 'cz', label: 'Čeština', title: 'TechnoMage: Return of Eternity', base: 'en',
        translator: 'Ondřej Regal (Corvus)',
        file: 'technomage-cs.zip', url: 'translations/technomage-cs.zip', size: 297293,
        sha256: '7616ef73b18e9de9971ec3da87309eeaa8cb17c99b9d7d4765e691c07b113701',
        archived: { file: 'technomage-cz.zip', size: 493256,
          url: 'https://web.archive.org/web/20261212150359if_/https://www.abcgames.cz/download/file.ashx?s=7&id=1374',
          sha256: 'e003c8cf95432b1f17362bb4f974d779fd05d9233f226dd1f3b8714215e47eec' } },
    ],
  },
};

/* The game's icon on the page: the tab's and every img.game-icon. */
export function showIcon(game) {
  for (const l of document.querySelectorAll('link[rel=icon]')) l.href = game.icon;
  for (const i of document.querySelectorAll('img.game-icon')) i.src = game.icon;
}

/* The game a page is for (?game=<id>); there is one. */
export function gameOf(location) {
  const p = new URLSearchParams(location.search).get('game');
  return GAMES[p] || GAMES.technomage;
}
