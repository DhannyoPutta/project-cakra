// Every sign that an equation knows by a name or as it is typed.
//
// The two lists of signs are from `src/symbols.ts` of KaTeX 0.19.4 (MIT, see
// fonts/KaTeX-LICENSE.txt).

/// A sign and what it is: `letter`, `ord`, `bin`, `rel`, `open`, `close`, `punct` or `inner`. A letter
/// leans, all others stand. `isAms` when it is in the font of the AMS.
typedef Known = ({String text, String kind, bool isAms});

const Map<String, String> _named = {
  'rel':
      r'\equiv ≡ \prec ≺ \succ ≻ \sim ∼ \perp ⊥ \preceq ⪯ \succeq ⪰ \simeq ≃ \mid ∣ \ll ≪ \gg ≫ \asymp ≍ \parallel ∥ \bowtie ⋈ \smile ⌣ \sqsubseteq ⊑ '
      r'\sqsupseteq ⊒ \doteq ≐ \frown ⌢ \ni ∋ \propto ∝ \vdash ⊢ \dashv ⊣ \owns ∋ \longleftarrow ⟵ \Leftarrow ⇐ \Longleftarrow ⟸ \longrightarrow ⟶ '
      r'\Rightarrow ⇒ \Longrightarrow ⟹ \leftrightarrow ↔ \longleftrightarrow ⟷ \Leftrightarrow ⇔ \Longleftrightarrow ⟺ \mapsto ↦ \longmapsto ⟼ \nearrow ↗ '
      r'\hookleftarrow ↩ \hookrightarrow ↪ \searrow ↘ \leftharpoonup ↼ \rightharpoonup ⇀ \swarrow ↙ \leftharpoondown ↽ \rightharpoondown ⇁ \nwarrow ↖ '
      r'\rightleftharpoons ⇌ \Join ⋈ \approx ≈ \cong ≅ \ge ≥ \geq ≥ \gets ← \gt > \in ∈ \subset ⊂ \supset ⊃ \subseteq ⊆ \supseteq ⊇ \models ⊨ \leftarrow ← '
      r'\le ≤ \leq ≤ \lt < \rightarrow → \to → \uparrow ↑ \Uparrow ⇑ \downarrow ↓ \Downarrow ⇓ \updownarrow ↕ \Updownarrow ⇕',
  'punct':
      r'\ldotp . \cdotp ⋅ · ⋅',
  'ord':
      r'\# # \& & \aleph ℵ \forall ∀ \hbar ℏ \exists ∃ \nabla ∇ \flat ♭ \ell ℓ \natural ♮ \clubsuit ♣ \wp ℘ \sharp ♯ \diamondsuit ♢ \Re ℜ \heartsuit ♡ '
      r'\Im ℑ \spadesuit ♠ \S § \P ¶ \dag † \ddag ‡ ` ‘ \$ $ \% % \_ _ \angle ∠ \infty ∞ \prime ′ \triangle △ \Gamma Γ \Delta Δ \Theta Θ \Lambda Λ \Xi Ξ '
      r'\Pi Π \Sigma Σ \Upsilon Υ \Phi Φ \Psi Ψ \Omega Ω Α A Β B Ε E Ζ Z Η H Ι I Κ K Μ M Ν N Ο O Ρ P Τ T Χ X \neg ¬ \lnot ¬ \top ⊤ \bot ⊥ \emptyset ∅ '
      r'\surd √ \partial ∂ \backslash \ \vert ∣ \| ∥ \Vert ∥ \varvdots ⋮ \degree ° \pounds £ \mathsterling £',
  'close':
      r'\rmoustache ⎱ \rgroup ⟯ \rangle ⟩ \rvert ∣ \rVert ∥ \} } \rbrace } \rbrack ] \rparen ) \rfloor ⌋ \rceil ⌉',
  'open':
      r'\lmoustache ⎰ \lgroup ⟮ \langle ⟨ \lvert ∣ \lVert ∥ \{ { \lbrace { \lbrack [ \lparen ( \lfloor ⌊ \lceil ⌈',
  'bin':
      r'\mp ∓ \ominus ⊖ \uplus ⊎ \sqcap ⊓ \ast ∗ \sqcup ⊔ \bigcirc ◯ \bullet ∙ \ddagger ‡ \wr ≀ \amalg ⨿ \And & * ∗ - − \cdot ⋅ \circ ∘ \div ÷ \pm ± '
      r'\times × \cap ∩ \cup ∪ \setminus ∖ \land ∧ \lor ∨ \wedge ∧ \vee ∨ \odot ⊙ \oplus ⊕ \otimes ⊗ \oslash ⊘ \bigtriangleup △ \bigtriangledown ▽ '
      r'\dagger † \diamond ⋄ \star ⋆ \triangleleft ◃ \triangleright ▹',
  'rel ams':
      r'\nless ≮ \lneq ⪇ \lneqq ≨ \lnsim ⋦ \lnapprox ⪉ \nprec ⊀ \npreceq ⋠ \precnsim ⋨ \precnapprox ⪹ \nsim ≁ \nmid ∤ \nvdash ⊬ \nvDash ⊭ \ntriangleleft ⋪ '
      r'\ntrianglelefteq ⋬ \subsetneq ⊊ \subsetneqq ⫋ \ngtr ≯ \gneq ⪈ \gneqq ≩ \gnsim ⋧ \gnapprox ⪊ \nsucc ⊁ \nsucceq ⋡ \succnsim ⋩ \succnapprox ⪺ \ncong ≆ '
      r'\nparallel ∦ \nVDash ⊯ \ntriangleright ⋫ \ntrianglerighteq ⋭ \supsetneq ⊋ \supsetneqq ⫌ \nVdash ⊮ \precneqq ⪵ \succneqq ⪶ \nleftarrow ↚ '
      r'\nrightarrow ↛ \nLeftarrow ⇍ \nRightarrow ⇏ \nleftrightarrow ↮ \nLeftrightarrow ⇎ \vartriangle △ \leqq ≦ \leqslant ⩽ \eqslantless ⪕ \lesssim ≲ '
      r'\lessapprox ⪅ \approxeq ≊ \lll ⋘ \lessgtr ≶ \lesseqgtr ⋚ \lesseqqgtr ⪋ \doteqdot ≑ \risingdotseq ≓ \fallingdotseq ≒ \backsim ∽ \backsimeq ⋍ '
      r'\subseteqq ⫅ \Subset ⋐ \sqsubset ⊏ \preccurlyeq ≼ \curlyeqprec ⋞ \precsim ≾ \precapprox ⪷ \vartriangleleft ⊲ \trianglelefteq ⊴ \vDash ⊨ \Vvdash ⊪ '
      r'\smallsmile ⌣ \smallfrown ⌢ \bumpeq ≏ \Bumpeq ≎ \geqq ≧ \geqslant ⩾ \eqslantgtr ⪖ \gtrsim ≳ \gtrapprox ⪆ \ggg ⋙ \gtrless ≷ \gtreqless ⋛ '
      r'\gtreqqless ⪌ \eqcirc ≖ \circeq ≗ \triangleq ≜ \thicksim ∼ \thickapprox ≈ \supseteqq ⫆ \Supset ⋑ \sqsupset ⊐ \succcurlyeq ≽ \curlyeqsucc ⋟ '
      r'\succsim ≿ \succapprox ⪸ \vartriangleright ⊳ \trianglerighteq ⊵ \Vdash ⊩ \shortmid ∣ \shortparallel ∥ \between ≬ \pitchfork ⋔ \varpropto ∝ '
      r'\blacktriangleleft ◀ \therefore ∴ \backepsilon ∍ \blacktriangleright ▶ \because ∵ \llless ⋘ \gggtr ⋙ \eqsim ≂ \Doteq ≑ \dashrightarrow ⇢ '
      r'\dashleftarrow ⇠ \leftleftarrows ⇇ \leftrightarrows ⇆ \Lleftarrow ⇚ \twoheadleftarrow ↞ \leftarrowtail ↢ \looparrowleft ↫ \leftrightharpoons ⇋ '
      r'\curvearrowleft ↶ \circlearrowleft ↺ \Lsh ↰ \upuparrows ⇈ \upharpoonleft ↿ \downharpoonleft ⇃ \multimap ⊸ \leftrightsquigarrow ↭ '
      r'\rightrightarrows ⇉ \rightleftarrows ⇄ \twoheadrightarrow ↠ \rightarrowtail ↣ \looparrowright ↬ \curvearrowright ↷ \circlearrowright ↻ \Rsh ↱ '
      r'\downdownarrows ⇊ \upharpoonright ↾ \downharpoonright ⇂ \rightsquigarrow ⇝ \leadsto ⇝ \Rrightarrow ⇛ \restriction ↾ \nsubseteq ⊈ \nsupseteq ⊉ '
      r'\ngeq ≱ \nleq ≰',
  'bin ams':
      r'\unlhd ⊴ \unrhd ⊵ \lessdot ⋖ \gtrdot ⋗ \lhd ⊲ \rhd ⊳ \dotplus ∔ \smallsetminus ∖ \Cap ⋒ \Cup ⋓ \doublebarwedge ⩞ \boxminus ⊟ \boxplus ⊞ '
      r'\divideontimes ⋇ \ltimes ⋉ \rtimes ⋊ \leftthreetimes ⋋ \rightthreetimes ⋌ \curlywedge ⋏ \curlyvee ⋎ \circleddash ⊝ \circledast ⊛ \centerdot ⋅ '
      r'\intercal ⊺ \doublecap ⋒ \doublecup ⋓ \boxtimes ⊠ \barwedge ⊼ \veebar ⊻ \circledcirc ⊚ \boxdot ⊡',
  'ord ams':
      r'\hslash ℏ \triangledown ▽ \lozenge ◊ \circledS Ⓢ \circledR ® \measuredangle ∡ \nexists ∄ \mho ℧ \Finv Ⅎ \Game ⅁ \backprime ‵ \blacktriangle ▲ '
      r'\blacktriangledown ▼ \blacksquare ■ \blacklozenge ⧫ \bigstar ★ \sphericalangle ∢ \complement ∁ \eth ð \diagup ╱ \diagdown ╲ \square □ \Box □ '
      r'\Diamond ◊ \yen ¥ \checkmark ✓ \beth ℶ \daleth ℸ \gimel ℷ \digamma ϝ \varkappa ϰ \varnothing ∅ \maltese ✠',
  'letter':
      r'\alpha α \beta β \gamma γ \delta δ \epsilon ϵ \zeta ζ \eta η \theta θ \iota ι \kappa κ \lambda λ \mu μ \nu ν \xi ξ \omicron ο \pi π \rho ρ \sigma σ '
      r'\tau τ \upsilon υ \phi ϕ \chi χ \psi ψ \omega ω \varepsilon ε \vartheta ϑ \varpi ϖ \varrho ϱ \varsigma ς \varphi φ',
  'inner':
      r'\mathellipsis … \ldots … \ddots ⋱',
};

const Map<String, String> _typed = {
  'ord': r'0123456789ℵ∀ℏ∃∇♭ℓ♮♣℘♯♢ℜ♡ℑ♠§¶∠∞ΓΔΘΛΞΠΣΥΦΨΩ¬∂∣ıȷ°£/@.',
  'rel': r'≡≺≻∼⪯⪰≃∣≪≫≍⋈⌣⊑⊒≐⌢∋∝⊢⊣⟵⇐⟸⟶⇒⟹↔⟷⇔⟺↦⟼↗↩↪↘↼⇀↙↽⇁↖⇌=:≈≅≥>∈⊂⊃⊆⊇←≤<→↑⇑↓⇓↕⇕',
  'close': r'⎱⟯?!⟩])⌋⌉',
  'open': r'⎰⟮⟨[(⌊⌈',
  'bin': r'∓⊖⊎⊓⊔◯∙≀∗+−⋅∘÷±×∩∪∖∧∨⊙⊕⊗⊘',
  'rel ams': r'≮⪇≨⋦⪉⊀⋠⋨⪹≁∤⊬⊭⋬⊊⫋≯⪈≩⋧⪊⊁⋡⋩⪺≆∦⊯⋭⊋⫌⊮⪵⪶↚↛⇍⇏↮⇎≦⩽⪕≲⪅≊⋘≶⋚⪋≓≒∽⋍⫅⋐⊏≼⋞≾⪷⊨⊪≏≎≧⩾⪖≳⪆⋙≷⋛⪌≖≗≜⫆⋑⊐≽⋟≿⪸⊩≬⋔∴∵≂≑⇢⇠⇇⇆⇚↞↢↫⇋↶↺↰⇈↿⇃⊸↭⇉⇄↠↣↬↷↻↱⇊↾⇂⇝⇛⊈⊉≱≰',
  'ord ams': r'∡Ⅎ⅁∢∁ð¥✓ℶℸℷϝ',
  'open ams': r'┌└',
  'close ams': r'┐┘',
  'bin ams': r'∔⋒⋓⩞⊟⊞⋇⋉⋊⋋⋌⋏⋎⊝⊛⊺⊠⊼⊻⊚⊡',
  'letter': r'αβγδϵζηθικλμνξοπρστυϕχψωεϑϖϱςφABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz',
  'punct': r',;',
  'inner': r'…⋯⋱',
};
/// `\alpha`, or a letter as it is typed.
final Map<String, Known> signs = _all();

Map<String, Known> _all() {
  final all = <String, Known>{};
  for (final MapEntry(:key, :value) in _typed.entries) {
    for (final code in value.runes) {
      all[String.fromCharCode(code)] = _known(String.fromCharCode(code), key);
    }
  }
  for (final MapEntry(:key, :value) in _named.entries) {
    final words = value.split(' ');
    for (var i = 0; i + 1 < words.length; i += 2) {
      all[words[i]] = _known(words[i + 1], key);
    }
  }
  return all;
}

Known _known(String text, String kind) => (text: text, kind: kind.split(' ').first, isAms: kind.endsWith(' ams'));

/// What stands for a longer text.
const Map<String, String> shorts = {
  r'\R': r'\mathbb{R}', r'\N': r'\mathbb{N}', r'\Z': r'\mathbb{Z}', r'\C': r'\mathbb{C}', r'\Q': r'\mathbb{Q}',
  r'\Reals': r'\mathbb{R}', r'\reals': r'\mathbb{R}', r'\natnums': r'\mathbb{N}', r'\Complex': r'\mathbb{C}', r'\cnums': r'\mathbb{C}',
  'ℝ': r'\mathbb{R}', 'ℕ': r'\mathbb{N}', 'ℤ': r'\mathbb{Z}', 'ℂ': r'\mathbb{C}', 'ℚ': r'\mathbb{Q}', 'ℙ': r'\mathbb{P}', 'ℍ': r'\mathbb{H}',
  '𝔼': r'\mathbb{E}', '𝕍': r'\mathbb{V}',
  'ℎ': 'h', '≠': r'\neq', '∉': r'\notin', '⋮': r'\vdots', '≔': r'\coloneqq', '≕': r'\eqqcolon', '√': r'\surd', '′': "'", '″': "''", '⟂': r'\perp',
  r'\iff': r'\;\Longleftrightarrow\;', r'\implies': r'\;\Longrightarrow\;', r'\impliedby': r'\;\Longleftarrow\;',
  r'\neq': r'\mathrel{\not=}', r'\ne': r'\mathrel{\not=}', r'\notin': r'\mathrel{{\in}\mathllap{/\mskip1mu}}', r'\notni': r'\mathrel{\not\ni}',
  r'\coloneqq': r'\mathrel{\vcentcolon\mskip-1.2mu=}', r'\colonequals': r'\mathrel{\vcentcolon\mskip-1.2mu=}',
  r'\eqqcolon': r'\mathrel{=\mskip-1.2mu\vcentcolon}',
  r'\vcentcolon': r'\mathrel{\mathop{:}}', r'\colon': r'\mathpunct{:}\mskip6mu',
  r'\argmin': r'\operatorname*{arg\,min}', r'\argmax': r'\operatorname*{arg\,max}', r'\limsup': r'\operatorname*{lim\,sup}',
  r'\liminf': r'\operatorname*{lim\,inf}',
  r'\plim': r'\mathop{\operatorname{plim}}\limits', r'\injlim': r'\operatorname*{inj\,lim}', r'\projlim': r'\operatorname*{proj\,lim}',
  r'\varGamma': r'\mathit{\Gamma}', r'\varDelta': r'\mathit{\Delta}', r'\varTheta': r'\mathit{\Theta}', r'\varLambda': r'\mathit{\Lambda}',
  r'\varXi': r'\mathit{\Xi}', r'\varPi': r'\mathit{\Pi}',
  r'\varSigma': r'\mathit{\Sigma}', r'\varUpsilon': r'\mathit{\Upsilon}', r'\varPhi': r'\mathit{\Phi}', r'\varPsi': r'\mathit{\Psi}',
  r'\varOmega': r'\mathit{\Omega}',
  r'\bmod': r'\mathchoice{\mskip1mu}{\mskip1mu}{\mskip5mu}{\mskip5mu}\mathbin{\mathrm{mod}}\mathchoice{\mskip1mu}{\mskip1mu}{\mskip5mu}{\mskip5mu}',
  r'\dotsm': r'\cdots', r'\dotsi': r'\!\cdots', r'\dotsx': r'\ldots\,', r'\quad': r'\hskip1em', r'\qquad': r'\hskip2em', r'\enspace': r'\hskip.5em',
  r'\enskip': r'\hskip.5em',
  r'\,': r'\mskip3mu', r'\thinspace': r'\mskip3mu', r'\:': r'\mskip4mu', r'\>': r'\mskip4mu', r'\medspace': r'\mskip4mu', r'\;': r'\mskip5mu',
  r'\thickspace': r'\mskip5mu',
  r'\!': r'\mskip-3mu', r'\negthinspace': r'\mskip-3mu', r'\negmedspace': r'\mskip-4mu', r'\negthickspace': r'\mskip-5mu',
  r'\i': r'\imath', r'\j': r'\jmath', r'\infin': r'\infty', r'\empty': r'\emptyset', r'\isin': r'\in', r'\exist': r'\exists', r'\plusmn': r'\pm',
  r'\sdot': r'\cdot', r'\bull': r'\bullet',
  r'\sub': r'\subset', r'\sube': r'\subseteq', r'\supe': r'\supseteq', r'\lang': r'\langle', r'\rang': r'\rangle', r'\alef': r'\aleph', r'\real': r'\Re',
  r'\image': r'\Im',
};

/// The names of functions. Below those that are `true`, a limit stands in a block.
const Map<String, bool> functions = {
  'arcsin': false, 'arccos': false, 'arctan': false, 'arg': false, 'cos': false, 'cosec': false, 'cosh': false, 'cot': false, 'coth': false, 'csc': false,
  'deg': false, 'dim': false,
  'exp': false, 'hom': false, 'ker': false, 'lg': false, 'ln': false, 'log': false, 'sec': false, 'sin': false, 'sinh': false, 'tan': false, 'tanh': false,
  'det': true, 'gcd': true, 'inf': true, 'lim': true, 'max': true, 'min': true, 'Pr': true, 'sup': true,
};

/// The signs that are larger in a block. Below those that are `true`, a limit stands there.
const Map<String, ({String text, bool hasLimits})> operators = {
  r'\sum': (text: '∑', hasLimits: true), r'\prod': (text: '∏', hasLimits: true), r'\coprod': (text: '∐', hasLimits: true),
  r'\bigcap': (text: '⋂', hasLimits: true), r'\bigcup': (text: '⋃', hasLimits: true), r'\bigvee': (text: '⋁', hasLimits: true),
  r'\bigwedge': (text: '⋀', hasLimits: true),
  r'\bigoplus': (text: '⨁', hasLimits: true), r'\bigotimes': (text: '⨂', hasLimits: true), r'\bigodot': (text: '⨀', hasLimits: true),
  r'\biguplus': (text: '⨄', hasLimits: true), r'\bigsqcup': (text: '⨆', hasLimits: true),
  r'\int': (text: '∫', hasLimits: false), r'\iint': (text: '∬', hasLimits: false), r'\iiint': (text: '∭', hasLimits: false),
  r'\oint': (text: '∮', hasLimits: false),
  '∑': (text: '∑', hasLimits: true), '∏': (text: '∏', hasLimits: true), '∐': (text: '∐', hasLimits: true), '∫': (text: '∫', hasLimits: false),
  '∬': (text: '∬', hasLimits: false),
  '∭': (text: '∭', hasLimits: false), '∮': (text: '∮', hasLimits: false), '⋂': (text: '⋂', hasLimits: true), '⋃': (text: '⋃', hasLimits: true),
  '⋁': (text: '⋁', hasLimits: true), '⋀': (text: '⋀', hasLimits: true),
};

/// The accents of one letter, as they are in the font. `\vec` is drawn.
const Map<String, String> accents = {
  r'\hat': '^', r'\bar': 'ˉ', r'\tilde': '~', r'\vec': 'vec', r'\dot': '˙', r'\ddot': '¨', r'\check': 'ˇ', r'\breve': '˘', r'\acute': 'ˊ', r'\grave': 'ˋ',
  r'\mathring': '˚',
};

/// What grows with what is under or over it, and its drawing.
const wide = {
  r'\widehat', r'\widecheck', r'\widetilde', r'\overrightarrow', r'\overleftarrow', r'\overleftrightarrow', r'\Overrightarrow', r'\underrightarrow',
  r'\underleftarrow', r'\underleftrightarrow',
};
const longArrows = {r'\xrightarrow', r'\xleftarrow', r'\xleftrightarrow', r'\xRightarrow', r'\xLeftarrow', r'\xLeftrightarrow', r'\xmapsto', r'\xlongequal'};

/// The font that a command chooses for signs, for the rest of a group, and for words.
const Map<String, String> signFonts = {
  r'\mathbf': 'Main-Bold', r'\bold': 'Main-Bold', r'\mathrm': 'Main-Regular', r'\mathup': 'Main-Regular', r'\mathit': 'Main-Italic',
  r'\mathnormal': 'Math-Italic', r'\mathbb': 'AMS-Regular', r'\Bbb': 'AMS-Regular',
  r'\mathcal': 'Caligraphic-Regular', r'\mathscr': 'Script-Regular', r'\mathsf': 'SansSerif-Regular', r'\mathtt': 'Typewriter-Regular', r'\boldsymbol': 'bold',
  r'\bm': 'bold', r'\pmb': 'bold',
};
  const Map<String, String> switches = {r'\bf': 'Main-Bold', r'\rm': 'Main-Regular', r'\it': 'Main-Italic', r'\sf': 'SansSerif-Regular',
  r'\tt': 'Typewriter-Regular', r'\cal': 'Caligraphic-Regular'};
const wordFonts = {r'\text', r'\textrm', r'\textnormal', r'\textbf', r'\textmd', r'\textit', r'\textup', r'\emph', r'\textsf', r'\texttt', r'\mbox', r'\hbox'};

/// What can grow around something, by all of its names.
const Map<String, String> delimiters = {
  '(': '(', ')': ')', '[': '[', ']': ']', r'\lparen': '(', r'\rparen': ')', r'\lbrack': '[', r'\rbrack': ']', r'\{': '{', r'\}': '}', r'\lbrace': '{',
  r'\rbrace': '}',
  '<': '⟨', '>': '⟩', r'\lt': '⟨', r'\gt': '⟩', r'\langle': '⟨', r'\rangle': '⟩', '⟨': '⟨', '⟩': '⟩', r'\lfloor': '⌊', r'\rfloor': '⌋', r'\lceil': '⌈',
  r'\rceil': '⌉', '⌊': '⌊', '⌋': '⌋', '⌈': '⌈', '⌉': '⌉',
  '|': '∣', r'\vert': '∣', r'\lvert': '∣', r'\rvert': '∣', r'\|': '∥', r'\Vert': '∥', r'\lVert': '∥', r'\rVert': '∥', '/': '/', r'\backslash': r'\',
  r'\uparrow': '↑', r'\downarrow': '↓', r'\updownarrow': '↕', r'\Uparrow': '⇑', r'\Downarrow': '⇓', r'\Updownarrow': '⇕', '.': '',
};

/// Colours by a name that the web knows too.
const Map<String, int> colourNames = {
  'black': 0x000000, 'white': 0xffffff, 'gray': 0x808080, 'grey': 0x808080, 'red': 0xff0000, 'green': 0x008000, 'blue': 0x0000ff, 'orange': 0xffa500,
  'purple': 0x800080, 'teal': 0x008080,
  'brown': 0xa52a2a, 'pink': 0xffc0cb, 'cyan': 0x00ffff, 'magenta': 0xff00ff, 'yellow': 0xffff00, 'navy': 0x000080, 'maroon': 0x800000, 'olive': 0x808000,
  'lime': 0x00ff00, 'violet': 0xee82ee,
};

/// Signs inside of `\text{…}`.
const Map<String, String> wordSigns = {
  r'\$': r'$', r'\%': '%', r'\&': '&', r'\#': '#', r'\_': '_', r'\{': '{', r'\}': '}', r'\textbackslash': r'\', r'\textasciitilde': '~',
  r'\textasciicircum': '^', r'\textless': '<', r'\textgreater': '>',
  r'\textbar': '|', r'\ldots': '…', r'\dots': '…', r'\textellipsis': '…', r'\textendash': '–', r'\textemdash': '—', r'\degree': '°', r'\textdegree': '°',
  r'\pounds': '£', r'\S': '§', r'\P': '¶',
  r'\ss': 'ß', r'\ae': 'æ', r'\oe': 'œ', r'\o': 'ø', r'\AE': 'Æ', r'\OE': 'Œ', r'\O': 'Ø', r'\i': 'ı', r'\j': 'ȷ', r'\checkmark': '✓',
};

/// Letters with a mark, which the fonts have only apart: after each mark, pairs of the letter and its base.
const _marked = {
  'ˋ': 'àaèeìıòoùuÀAÈEÌIÒOÙU', 'ˊ': 'áaéeíıóoúuýyćcńnśsźzÁAÉEÍIÓOÚUÝYĆCŃNŚSŹZ', 'ˆ': 'âaêeîıôoûuÂAÊEÎIÔOÛU', '¨': 'äaëeïıöoüuÿyÄAËEÏIÖOÜU',
  '˜': 'ãañnõoÃAÑNÕO', '˚': 'åaůuÅAŮU', 'ˇ': 'čcďděeňnřršsžzČCĎDĚEŇNŘRŠSŽZ', '¸': 'çcşsÇCŞS', '˘': 'ăağgĂAĞG', '˙': 'żzėeŻZİI', 'ˉ': 'āaēeīıōoūuĀAĒEĪIŌOŪU',
};
final Map<String, (String mark, String letter)> accented = {
  for (final MapEntry(:key, :value) in _marked.entries) for (var i = 0; i + 1 < value.length; i += 2) value[i]: (key, value[i + 1]),
};
