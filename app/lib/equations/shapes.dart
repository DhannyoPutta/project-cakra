// The parts of an equation that no font has at every size: tall brackets, long arrows and braces,
// wide accents.
//
// All drawings are from `src/svgGeometry.ts` of KaTeX 0.19.4 (MIT, see fonts/KaTeX-LICENSE.txt), in
// the letters of an SVG path and in thousandths of the size of the letters.

import 'dart:ui';

const Map<String, String> shapes = {
  'vec':
      'M377 20c0-5.333 1.833-10 5.5-14S391 0 397 0c4.667 0 8.667 1.667 12 5 3.333 2.667 6.667 9 10 19 6.667 24.667 20.333 43.667 41 57 7.333 4.667 11 '
      '10.667 11 18 0 6-1 10-3 12s-6.667 5-14 9c-28.667 14.667-53.667 35.667-75 63 -1.333 1.333-3.167 3.5-5.5 6.5s-4 4.833-5 5.5c-1 .667-2.5 1.333-4.5 '
      '2s-4.333 1 -7 1c-4.667 0-9.167-1.833-13.5-5.5S337 184 337 178c0-12.667 15.667-32.333 47-59 H213l-171-1c-8.667-6-13-12.333-13-19 0-4.667 '
      '4.333-11.333 13-20h359 c-16-25.333-24-45-24-59z',
  'widehat1': 'M529 0h5l519 115c5 1 9 5 9 10 0 1-1 2-1 3l-4 22 c-1 5-5 9-11 9h-2L532 67 19 159h-2c-5 0-9-4-11-9l-5-22c-1-6 2-12 8-13z',
  'widehat2': 'M1181 0h2l1171 176c6 0 10 5 10 11l-2 23c-1 6-5 10 -11 10h-1L1182 67 15 220h-1c-6 0-10-4-11-10l-2-23c-1-6 4-11 10-11z',
  'widehat3': 'M1181 0h2l1171 236c6 0 10 5 10 11l-2 23c-1 6-5 10 -11 10h-1L1182 67 15 280h-1c-6 0-10-4-11-10l-2-23c-1-6 4-11 10-11z',
  'widehat4': 'M1181 0h2l1171 296c6 0 10 5 10 11l-2 23c-1 6-5 10 -11 10h-1L1182 67 15 340h-1c-6 0-10-4-11-10l-2-23c-1-6 4-11 10-11z',
  'widecheck1':
      'M529,159h5l519,-115c5,-1,9,-5,9,-10c0,-1,-1,-2,-1,-3l-4,-22c-1, -5,-5,-9,-11,-9h-2l-512,92l-513,-92h-2c-5,0,-9,4,-11,9l-5,22c-1,6,2,12,8,13z',
  'widecheck2':
      'M1181,220h2l1171,-176c6,0,10,-5,10,-11l-2,-23c-1,-6,-5,-10, -11,-10h-1l-1168,153l-1167,-153h-1c-6,0,-10,4,-11,10l-2,23c-1,6,4,11,10,11z',
  'widecheck3':
      'M1181,280h2l1171,-236c6,0,10,-5,10,-11l-2,-23c-1,-6,-5,-10, -11,-10h-1l-1168,213l-1167,-213h-1c-6,0,-10,4,-11,10l-2,23c-1,6,4,11,10,11z',
  'widecheck4':
      'M1181,340h2l1171,-296c6,0,10,-5,10,-11l-2,-23c-1,-6,-5,-10, -11,-10h-1l-1168,273l-1167,-273h-1c-6,0,-10,4,-11,10l-2,23c-1,6,4,11,10,11z',
  'tilde1':
      'M200 55.538c-77 0-168 73.953-177 73.953-3 0-7 -2.175-9-5.437L2 97c-1-2-2-4-2-6 0-4 2-7 5-9l20-12C116 12 171 0 207 0c86 0 114 68 191 68 78 0 168-68 '
      '177-68 4 0 7 2 9 5l12 19c1 2.175 2 4.35 2 6.525 0 4.35-2 7.613-5 9.788l-19 13.05c-92 63.077-116.937 75.308-183 76.128 '
      '-68.267.847-113-73.952-191-73.952z',
  'tilde2':
      'M344 55.266c-142 0-300.638 81.316-311.5 86.418 -8.01 3.762-22.5 10.91-23.5 5.562L1 120c-1-2-1-3-1-4 0-5 3-9 8-10l18.4-9C160.9 31.9 283 0 358 0c148 '
      '0 188 122 331 122s314-97 326-97c4 0 8 2 10 7l7 21.114 c1 2.14 1 3.21 1 4.28 0 5.347-3 9.626-7 10.696l-22.3 12.622C852.6 158.372 751 181.476 676 '
      '181.476c-149 0-189-126.21-332-126.21z',
  'tilde3':
      'M786 59C457 59 32 175.242 13 175.242c-6 0-10-3.457 -11-10.37L.15 138c-1-7 3-12 10-13l19.2-6.4C378.4 40.7 634.3 0 804.3 0c337 0 411.8 157 746.8 157 '
      '328 0 754-112 773-112 5 0 10 3 11 9l1 14.075c1 8.066-.697 16.595-6.697 17.492l-21.052 7.31c-367.9 98.146-609.15 122.696-778.15 122.696 -338 '
      '0-409-156.573-744-156.573z',
  'tilde4':
      'M786 58C457 58 32 177.487 13 177.487c-6 0-10-3.345 -11-10.035L.15 143c-1-7 3-12 10-13l22-6.7C381.2 35 637.15 0 807.15 0c337 0 409 177 744 177 328 '
      '0 754-127 773-127 5 0 10 3 11 9l1 14.794c1 7.805-3 13.38-9 14.495l-20.7 5.574c-366.85 99.79-607.3 139.372-776.3 139.372-338 0-409 '
      '-175.236-744-175.236z',
  'leftarrow':
      'M400000 241H110l3-3c68.7-52.7 113.7-120 135-202 4-14.7 6-23 6-25 0-7.3-7-11-21-11-8 0-13.2.8-15.5 2.5-2.3 1.7-4.2 5.8 -5.5 12.5-1.3 4.7-2.7 10.3-4 '
      '17-12 48.7-34.8 92-68.5 130S65.3 228.3 18 247 c-10 4-16 7.7-18 11 0 8.7 6 14.3 18 17 47.3 18.7 87.8 47 121.5 85S196 441.3 208 490c.7 2 1.3 5 2 '
      '9s1.2 6.7 1.5 8c.3 1.3 1 3.3 2 6s2.2 4.5 3.5 5.5c1.3 1 3.3 1.8 6 2.5s6 1 10 1c14 0 21-3.7 21-11 0-2-2-10.3-6-25-20-79.3-65-146.7-135-202 '
      'l-3-3h399890zM100 241v40h399900v-40z',
  'rightarrow':
      'M0 241v40h399891c-47.3 35.3-84 78-110 128 -16.7 32-27.7 63.7-33 95 0 1.3-.2 2.7-.5 4-.3 1.3-.5 2.3-.5 3 0 7.3 6.7 11 20 11 8 0 13.2-.8 15.5-2.5 '
      '2.3-1.7 4.2-5.5 5.5-11.5 2-13.3 5.7-27 11-41 14.7-44.7 39-84.5 73-119.5s73.7-60.2 119-75.5c6-2 9-5.7 9-11s-3-9-9-11c-45.3-15.3-85 '
      '-40.5-119-75.5s-58.3-74.8-73-119.5c-4.7-14-8.3-27.3-11-40-1.3-6.7-3.2-10.8-5.5 -12.5-2.3-1.7-7.5-2.5-15.5-2.5-14 0-21 3.7-21 11 0 2 2 10.3 6 25 '
      '20.7 83.3 67 151.7 139 205zm0 0v40h399900v-40z',
  'doubleleftarrow':
      'M262 157 l10-10c34-36 62.7-77 86-123 3.3-8 5-13.3 5-16 0-5.3-6.7-8-20-8-7.3 0-12.2.5-14.5 1.5-2.3 1-4.8 4.5-7.5 10.5-49.3 97.3-121.7 169.3-217 '
      '216-28 14-57.3 25-88 33-6.7 2-11 3.8-13 5.5-2 1.7-3 4.2-3 7.5s1 5.8 3 7.5 c2 1.7 6.3 3.5 13 5.5 68 17.3 128.2 47.8 180.5 91.5 52.3 43.7 93.8 96.2 '
      '124.5 157.5 9.3 8 15.3 12.3 18 13h6c12-.7 18-4 18-10 0-2-1.7-7-5-15-23.3-46-52-87 -86-123l-10-10h399738v-40H218c328 0 0 0 0 '
      '0l-10-8c-26.7-20-65.7-43-117-69 2.7 -2 6-3.7 10-5 36.7-16 72.3-37.3 107-64l10-8h399782v-40z m8 0v40h399730v-40zm0 194v40h399730v-40z',
  'doublerightarrow':
      'M399738 392l -10 10c-34 36-62.7 77-86 123-3.3 8-5 13.3-5 16 0 5.3 6.7 8 20 8 7.3 0 12.2-.5 14.5-1.5 2.3-1 4.8-4.5 7.5-10.5 49.3-97.3 121.7-169.3 '
      '217-216 28-14 57.3-25 88 -33 6.7-2 11-3.8 13-5.5 2-1.7 3-4.2 3-7.5s-1-5.8-3-7.5c-2-1.7-6.3-3.5-13-5.5-68 '
      '-17.3-128.2-47.8-180.5-91.5-52.3-43.7-93.8-96.2-124.5-157.5-9.3-8-15.3-12.3-18 -13h-6c-12 .7-18 4-18 10 0 2 1.7 7 5 15 23.3 46 52 87 86 123l10 '
      '10H0v40h399782 c-328 0 0 0 0 0l10 8c26.7 20 65.7 43 117 69-2.7 2-6 3.7-10 5-36.7 16-72.3 37.3 -107 64l-10 8H0v40zM0 157v40h399730v-40zm0 '
      '194v40h399730v-40z',
  'leftmapsto': 'M40 281 V448H0V74H40V241H400000v40z',
  'longequal': 'M0 50 h400000 v40H0z m0 194h40000v40H0z',
  'leftbrace':
      'M6 548l-6-6v-35l6-11c56-104 135.3-181.3 238-232 57.3-28.7 117 -45 179-50h399577v120H403c-43.3 7-81 15-113 26-100.7 33-179.7 91-237 174-2.7 5-6 '
      '9-10 13-.7 1-7.3 1-20 1H6z',
  'midbrace':
      'M200428 334 c-100.7-8.3-195.3-44-280-108-55.3-42-101.7-93-139-153l-9-14c-2.7 4-5.7 8.7-9 14 -53.3 86.7-123.7 153-211 199-66.7 36-137.3 56.3-212 '
      '62H0V214h199568c178.3-11.7 311.7-78.3 403-201 6-8 9.7-12 11-12 .7-.7 6.7-1 18-1s17.3.3 18 1c1.3 0 5 4 11 12 44.7 59.3 101.3 106.3 170 141s145.3 '
      '54.3 229 60h199572v120z',
  'rightbrace':
      'M400000 542l -6 6h-17c-12.7 0-19.3-.3-20-1-4-4-7.3-8.3-10-13-35.3-51.3-80.8-93.8-136.5-127.5 s-117.2-55.8-184.5-66.5c-.7 '
      '0-2-.3-4-1-18.7-2.7-76-4.3-172-5H0V214h399571l6 1 c124.7 8 235 61.7 331 161 31.3 33.3 59.7 72.7 85 118l7 13v35z',
  'leftbraceunder':
      'M0 6l6-6h17c12.688 0 19.313.3 20 1 4 4 7.313 8.3 10 13 35.313 51.3 80.813 93.8 136.5 127.5 55.688 33.7 117.188 55.8 184.5 66.5.688 0 2 .3 4 1 '
      '18.688 2.7 76 4.3 172 5h399450v120H429l-6-1c-124.688-8-235-61.7 -331-161C60.687 138.7 32.312 99.3 7 54L0 41V6z',
  'midbraceunder':
      'M199572 214 c100.7 8.3 195.3 44 280 108 55.3 42 101.7 93 139 153l9 14c2.7-4 5.7-8.7 9-14 53.3-86.7 123.7-153 211-199 66.7-36 137.3-56.3 '
      '212-62h199568v120H200432c-178.3 11.7-311.7 78.3-403 201-6 8-9.7 12-11 12-.7.7-6.7 1-18 1s-17.3-.3-18-1c-1.3 0 '
      '-5-4-11-12-44.7-59.3-101.3-106.3-170-141s-145.3-54.3-229-60H0V214z',
  'rightbraceunder':
      'M399994 0l6 6v35l-6 11c-56 104-135.3 181.3-238 232-57.3 28.7-117 45-179 50H-300V214h399897c43.3-7 81-15 113-26 100.7-33 179.7-91 237 -174 2.7-5 '
      '6-9 10-13 .7-1 7.3-1 20-1h17z',};

typedef AccentShape = ({String path, double width, double height, double high});

/// Four of each, for more and more letters below it. `high` is in em.
final Map<String, List<AccentShape>> accentShapes = {
  for (final name in ['widehat', 'widecheck']) name: [
    (path: '${name}1', width: 1062, height: 239, high: 0.24), (path: '${name}2', width: 2364, height: 300, high: 0.3),
    (path: '${name}3', width: 2364, height: 360, high: 0.3), (path: '${name}4', width: 2364, height: 420, high: 0.42),
  ],
  'widetilde': const [
    (path: 'tilde1', width: 600, height: 260, high: 0.26), (path: 'tilde2', width: 1033, height: 286, high: 0.286),
    (path: 'tilde3', width: 2339, height: 306, high: 0.3), (path: 'tilde4', width: 2340, height: 312, high: 0.34),
  ],
};

const _right = (paths: ['rightarrow'], high: 0.522), _left = (paths: ['leftarrow'], high: 0.522), _both = (paths: ['leftarrow', 'rightarrow'], high: 0.522);

/// What gets as long as it has to be, and how high it is in em.
const Map<String, ({List<String> paths, double high})> stretchShapes = {
  'overrightarrow': _right, 'underrightarrow': _right, 'xrightarrow': _right, 'overleftarrow': _left, 'underleftarrow': _left, 'xleftarrow': _left,
  'overleftrightarrow': _both, 'underleftrightarrow': _both, 'xleftrightarrow': _both,
  'Overrightarrow': (paths: ['doublerightarrow'], high: 0.56), 'xRightarrow': (paths: ['doublerightarrow'], high: 0.56),
  'xLeftarrow': (paths: ['doubleleftarrow'], high: 0.56),
  'xLeftrightarrow': (paths: ['doubleleftarrow', 'doublerightarrow'], high: 0.56), 'xmapsto': (paths: ['leftmapsto', 'rightarrow'], high: 0.522),
  'xlongequal': (paths: ['longequal'], high: 0.334),
  'overbrace': (paths: ['leftbrace', 'midbrace', 'rightbrace'], high: 0.548),
  'underbrace': (paths: ['leftbraceunder', 'midbraceunder', 'rightbraceunder'], high: 0.548),
};

/// Alone, these show the end of their drawing.
const endsAt = {'rightarrow', 'doublerightarrow'};

/// How long an arrow is at least.
double longest(String name) => switch (name) {
  'xrightarrow' || 'xleftarrow' => 1.469,
  'xRightarrow' || 'xLeftarrow' => 1.526,
  'xleftrightarrow' || 'xLeftrightarrow' => 1.75,
  'xmapsto' => 1.5,
  _ => 0.888,
};

/// The pieces of a tall bracket in a font.
({String font, String top, String middle, String repeat, String bottom}) piecesOf(String sign) {
  const four = 'Size4-Regular', one = 'Size1-Regular';
  return switch (sign) {
    '(' => (font: four, top: '⎛', middle: '', repeat: '⎜', bottom: '⎝'),
    ')' => (font: four, top: '⎞', middle: '', repeat: '⎟', bottom: '⎠'),
    '[' => (font: four, top: '⎡', middle: '', repeat: '⎢', bottom: '⎣'),
    ']' => (font: four, top: '⎤', middle: '', repeat: '⎥', bottom: '⎦'),
    '⌊' => (font: four, top: '⎢', middle: '', repeat: '⎢', bottom: '⎣'),
    '⌋' => (font: four, top: '⎥', middle: '', repeat: '⎥', bottom: '⎦'),
    '⌈' => (font: four, top: '⎡', middle: '', repeat: '⎢', bottom: '⎢'),
    '⌉' => (font: four, top: '⎤', middle: '', repeat: '⎥', bottom: '⎥'),
    '{' => (font: four, top: '⎧', middle: '⎨', repeat: '⎪', bottom: '⎩'),
    '}' => (font: four, top: '⎫', middle: '⎬', repeat: '⎪', bottom: '⎭'),
    '↑' => (font: one, top: '↑', middle: '', repeat: '⏐', bottom: '⏐'),
    '↓' => (font: one, top: '⏐', middle: '', repeat: '⏐', bottom: '↓'),
    '↕' => (font: one, top: '↑', middle: '', repeat: '⏐', bottom: '↓'),
    '⇑' => (font: one, top: '⇑', middle: '', repeat: '‖', bottom: '‖'),
    '⇓' => (font: one, top: '‖', middle: '', repeat: '‖', bottom: '⇓'),
    '⇕' => (font: one, top: '⇑', middle: '', repeat: '‖', bottom: '⇓'),
    _ => (font: one, top: sign, middle: '', repeat: sign, bottom: sign),
  };
}

/// A tall bracket as one drawing with its width in em, with `room` in the middle.
(String, double)? tallShape(String sign, double room) => switch (sign) {
  '[' => ('M403 1759V84H666V0H319V1759v${room}v1759v84h347v-84H403z', 0.667),
  ']' => ('M347 1759V0H0V84H263V1759v${room}v1759H0v84H347z', 0.667),
  '∣' => ('M145 15v585v${room}v585$_foot v-585v${-room}v-585$_head', 0.333),
  '∥' => ('M145 15v585v${room}v585$_foot v-585v${-room}v-585$_head M367 15v585v${room}v585$_foot v-585v${-room}v-585$_head', 0.556),
  '⌊' => ('M319 602V0H403V602v${room}v1715h263v84H319z', 0.667),
  '⌋' => ('M263 602V0H347V602v${room}v1799H0v-84H263z', 0.667),
  '⌈' => ('M403 1759V84H666V0H319V1759v${room}v602h84z', 0.667),
  '⌉' => ('M347 1759V0H0V84H263V1759v${room}v602h84z', 0.667),
  '(' => (
    'M863 9c0-2-2-5-6-9c0 0-17 0-17 0c-12.7 0-19.3 .3-20 1c-5.3 5.3-10.3 11-15 17c-242.7 294.7-395.3 682-458 1162c-21.3 163.3-33.3 349-36 557l0 ${room + 84}'
        'c.2 6 0 26 0 60c2 159.3 10 310.7 24 454c53.3 528 210 949.7 470 1265c4.7 6 9.7 11.7 15 17c.7 .7 7 1 19 1c0 0 18 0 18 0c4-4 6-7 6-9'
        'c0-2.7-3.3-8.7-10-18c-135.3-192.7-235.5-414.3-300.5-665c-65-250.7-102.5-544.7-112.5-882c-2-104-3-167-3-189l0 ${-(room + 92)}'
        'c0-162.7 5.7-314 17-454c20.7-272 63.7-513 129-723c65.3-210 155.3-396.3 270-559c6.7-9.3 10-15.3 10-18z',
    0.875,
  ),
  ')' => (
    'M76 0c-16.7 0-25 3-25 9c0 2 2 6.3 6 13c21.3 28.7 42.3 60.3 63 95c96.7 156.7 172.8 332.5 228.5 527.5c55.7 195 92.8 416.5 111.5 664.5'
        'c11.3 139.3 17 290.7 17 454c0 28 1.7 43 3.3 45l0 ${room + 9}c-3 4-3.3 16.7-3.3 38c0 162-5.7 313.7-17 455c-18.7 248-55.8 469.3-111.5 664'
        'c-55.7 194.7-131.8 370.3-228.5 527c-20.7 34.7-41.7 66.3-63 95'
        'c-2 3.3-4 7-6 11c0 7.3 5.7 11 17 11c0 0 11 0 11 0c9.3 0 14.3-.3 15-1c5.3-5.3 10.3-11 15-17'
        'c242.7-294.7 395.3-681.7 458-1161c21.3-164.7 33.3-350.7 36-558l0 ${-(room + 144)}'
        'c-2-159.3-10-310.7-24-454c-53.3-528-210-949.7-470-1265c-4.7-6-9.7-11.7-15-17c-.7-.7-6.7-1-18-1z',
    0.875,
  ),
  _ => null,
};

const _foot = 'c2.667 10 9.667 15 21 15c10 0 16.667-5 20-15', _head = 'c-2.667-10-9.667-15-21-15c-10 0-16.667 5-20 15z';

/// The straight part between the pieces of a tall bracket.
String stemOf(String piece, double height) => switch (piece) {
  '⎪' => 'M384 0H504V${height}H384z',
  '⏐' => 'M312 0H355V${height}H312z',
  '‖' => 'M257 0H300V${height}H257zM478 0H521V${height}H478z',
  _ => '',
};

/// The sign of a root for a high body, with its line up to `width`.
String tallRoot(double height, double width) =>
    'M702 0H${width}V40H742v${height - 54}l-4 4-4 4c-.667 .7-2 1.5-4 2.5s-4.167 1.833-6.5 2.5-5.5 1-9.5 1h-12l-28-84'
    'c-16.667-52-96.667-294.333-240-727l-212-643-85 170'
    'c-4-3.333-8.333-7.667-13-13l-13-13l77-155 77-156c66 199.333 139 419.667 219 661l218 661z';

final _tokens = RegExp(r'[MmLlHhVvCcSsZz]|-?(?:\d+\.?\d*|\.\d+)');

/// Reads the part of SVG's paths that the drawings above use. Every place is changed on the way, because
/// some drawings are so long that a small place in them would be lost.
Path pathOf(String text, {double across = 1, double down = 1, Offset at = Offset.zero}) {
  final tokens = _tokens.allMatches(text).map((match) => match[0]!).toList(), path = Path();
  var i = 0, x = 0.0, y = 0.0, startX = 0.0, startY = 0.0, bendX = 0.0, bendY = 0.0, command = 'M';
  double number() => double.parse(tokens[i].startsWith('-.') ? '-0${tokens[i++].substring(1)}' : tokens[i].startsWith('.') ? '0${tokens[i++]}' : tokens[i++]);
  double px(double x) => at.dx + x * across;
  double py(double y) => at.dy + y * down;
  void line() => path.lineTo(px(x), py(y));
  while (i < tokens.length) {
    if (RegExp('[a-zA-Z]').hasMatch(tokens[i])) command = tokens[i++];
    final isOwn = command == command.toLowerCase(), fromX = isOwn ? x : 0.0, fromY = isOwn ? y : 0.0;
    switch (command.toLowerCase()) {
      case 'm':
        (x, y) = (fromX + number(), fromY + number());
        (startX, startY) = (x, y);
        path.moveTo(px(x), py(y));
        command = isOwn ? 'l' : 'L';
      case 'l':
        (x, y) = (fromX + number(), fromY + number());
        line();
      case 'h':
        x = fromX + number();
        line();
      case 'v':
        y = fromY + number();
        line();
      case 'c' || 's':
        final isSmooth = command.toLowerCase() == 's';
        final firstX = isSmooth ? 2 * x - bendX : fromX + number(), firstY = isSmooth ? 2 * y - bendY : fromY + number();
        (bendX, bendY) = (fromX + number(), fromY + number());
        (x, y) = (fromX + number(), fromY + number());
        path.cubicTo(px(firstX), py(firstY), px(bendX), py(bendY), px(x), py(y));
        continue;
      case 'z':
        path.close();
        (x, y) = (startX, startY);
    }
    (bendX, bendY) = (x, y);
  }
  return path;
}
