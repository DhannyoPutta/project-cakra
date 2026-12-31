// The same equations as KaTeX sets them, by their size.
//
// The widths are from Chrome, the heights and depths from KaTeX 0.19.4 itself, all in parts of the
// size of the letters.

import 'package:cakrawala_app/equations/read.dart';
import 'package:cakrawala_app/equations/set.dart';
import 'package:flutter_test/flutter_test.dart';

typedef Sized = (String text, double width, double height, double depth);

const List<Sized> blocks = [
  (r'''\bar{x} = \frac{1}{n}\sum_{i=1}^{n} x_i''', 5.3863, 1.6514, 1.2777),
  (r'''s^2 = \frac{\sum_{i=1}^{n}(x_i - \bar{x})^2}{n-1}''', 8.5211, 1.5038, 0.7693),
  (r'''f(x) = \frac{1}{\sigma\sqrt{2\pi}} e^{-\frac{1}{2}\left(\frac{x-\mu}{\sigma}\right)^2}''', 9.9122, 1.3214, 0.93),
  (r'''P(A \mid B) = \frac{P(B \mid A)\,P(A)}{P(B)}''', 11.952, 1.427, 0.936),
  (r'''\hat{\beta} = (X^\top X)^{-1} X^\top y''', 8.1098, 0.9579, 0.25),
  (r'''r_{xy} = \frac{\operatorname{cov}(X, Y)}{\sigma_X \sigma_Y}''', 7.2616, 1.427, 0.836),
  (r'''H(X) = -\sum_{x \in \mathcal{X}} p(x) \log_2 p(x)''', 12.2423, 1.05, 1.3217),
  (r'''D_{\mathrm{KL}}(P \parallel Q) = \int_{-\infty}^{\infty} p(x) \ln\frac{p(x)}{q(x)}\,dx''', 14.9887, 1.427, 0.9703),
  (r'''\sigma(z)_i = \frac{e^{z_i}}{\sum_{j=1}^{K} e^{z_j}} \quad \text{for } i = 1, \dots, K''', 15.1559, 1.3414, 1.307),
  (r'''\hat{y} = \begin{cases} 1 & \text{if } w^\top x + b > 0 \\ 0 & \text{otherwise} \end{cases}''', 10.5141, 1.75, 1.25),
  (r'''\Sigma = \begin{pmatrix} \sigma_1^2 & \rho\sigma_1\sigma_2 \\ \rho\sigma_1\sigma_2 & \sigma_2^2 \end{pmatrix}''', 9.4461, 1.45, 0.95),
  (r'''\theta^* = \argmin_{\theta \in \Theta} \mathbb{E}\left[ \left\| y - f_\theta(x) \right\|^2 \right]''', 12.8, 1.15, 0.9739),
  (r'''\begin{aligned} \mathcal{L}(\theta) &= \prod_{i=1}^n f(x_i; \theta) \\ \ell(\theta) &= \sum_{i=1}^n \ln f(x_i; \theta) \end{aligned}''', 9.0902, 3.3291, 2.8291),
  (r'''t = \frac{\bar{X}_1 - \bar{X}_2}{\sqrt{\frac{s_1^2}{n_1} + \frac{s_2^2}{n_2}}} \sim t_\nu''', 8.2117, 1.4971, 1.73),
  (r'''\binom{n}{k} p^k (1-p)^{n-k}''', 7.4175, 1.45, 0.95),
  (r'''\chi^2 = \sum_{i} \frac{(O_i - E_i)^2}{E_i}''', 8.6952, 1.4911, 1.2777),
  (r'''\sqrt[3]{\frac{a+b}{c}} \neq \sqrt{x^2+y^2}''', 8.8466, 1.6766, 0.7634),
  (r'''\lim_{n \to \infty} \left(1 + \frac{1}{n}\right)^n = e''', 8.2908, 1.5043, 0.95),
  (r'''\overbrace{a + b + c}^{\text{sum}} + \underbrace{x_1 + \dots + x_n}_{n \text{ terms}}''', 10.6898, 1.8438, 1.4286),
  (r'''\left\{ x \in \mathbb{R} \;\middle|\; \frac{x^2}{2} \le 1 \right\}''', 7.9502, 1.4911, 0.95),
  (r'''\frac{\partial L}{\partial w} \approx \frac{L(w+\epsilon) - L(w-\epsilon)}{2\epsilon}''', 12.027, 1.427, 0.686),
  (r'''\left[\begin{array}{cc|c} 1 & 0 & a \\ 0 & 1 & b \\ \hline 2 & 3 & c \end{array}\right]''', 5.8728, 2.05, 1.55),
  (r'''\left(\begin{matrix} 1 \\ 2 \\ 3 \\ 4 \\ 5 \end{matrix}\right) \left\{\begin{matrix} 1 \\ 2 \\ 3 \\ 4 \\ 5 \end{matrix}\right\} \left\lfloor\begin{matrix} 1 \\ 2 \\ 3 \\ 4 \\ 5 \end{matrix}\right\rceil''', 6.695, 3.25, 2.75),
  (r'''\sqrt{\begin{matrix} 1 \\ 2 \\ 3 \\ 4 \end{matrix}} + \left|\begin{matrix} 1 \\ 2 \\ 3 \end{matrix}\right| + \left\|\begin{matrix} 1 \\ 2 \\ 3 \end{matrix}\right\|''', 6.7787, 2.8778, 2.15),
  (r'''\widehat{ABC} \widetilde{xy} \vec{v} \dot{x} \ddot{x} \overline{AB} \underline{xy} \overrightarrow{AB} \hat{f}^2 \mathring{A}''', 11.072, 1.2053, 0.3944),
  (r'''X_n \xrightarrow{d} \mathcal{N}(0, 1) \xleftarrow[below]{} Y''', 10.2797, 1.1081, 0.6081),
  (r'''\boxed{E = mc^2} \iff \boldsymbol{\beta} \mathbf{x} \mathsf{ab} \mathtt{cd} \mathit{ef} \mathscr{L}''', 12.5911, 1.2041, 0.34),
  (r'''\sum_{\substack{i=1 \\ i \ne j}}^{n} a_{ij} \quad a \bmod b \quad a \equiv b \pmod{m}''', 15.3323, 1.6514, 2.0259),
  (r'''\big( \Big( \bigg( \Bigg( \big| \Big\| \bigg\rangle \Bigg]''', 4.8053, 1.75, 1.25),
  (r'''f'(x) = f''(x)^2 + x'_1 + {x}^{y^{z}}''', 11.0177, 0.93, 0.25),
  (r'''\cfrac{1}{1+\cfrac{1}{1+x}}''', 4.257, 1.59, 2.2493),
  (r'''\iint_D f \, dA = \oint_{\partial D} \bigcup_{i} A_i \cap \bigotimes_k V_k''', 13.1778, 1.36, 1.3021),
  (r'''x \stackrel{\text{def}}{=} y \overset{!}{=} z \underset{n}{\max} a \coloneqq b \notin C''', 10.7827, 1.153, 0.7),
  (r'''\color{red} a + \textcolor{#00f}{b + c} - d''', 5.5788, 0.6944, 0.0833),
  (r'''\begin{gathered} a = b \\ c + d = e + f \end{gathered} \qquad \begin{smallmatrix} a & b \\ c & d \end{smallmatrix}''', 8.9183, 1.6, 1.1),
  (r'''\text{a ``quote'' -- \textbf{bold} \textit{it} } \operatorname*{arg\,max}_{x} \max_x \sin x \Pr(X)''', 19.1634, 0.75, 0.8944),
  (r'''\lvert x \rvert \le \lVert y \rVert, -x, a = -b, 3{,}5, (-1)''', 13.5205, 0.75, 0.25),
  (r'''\frac{a}{b}^{c}_{d} + \hat{x}_1^2 + \Gamma_1 + f_1 + \int_0^1 + \int\limits_0^1''', 12.4723, 2.1122, 1.5782),
  (r'''\iint_D f \, dA''', 3.9337, 1.36, 0.9117),
  (r'''\oint_{\partial D} x''', 2.3544, 1.36, 0.9119),
  (r'''\bigcup_{i} A_i \cap \bigotimes_k V_k''', 6.1283, 1.05, 1.3021),
  (r'''\oint_{\partial D} \bigcup x''', 3.632, 1.36, 0.9119),
  (r'''\left.\frac{dy}{dx}\right|_{x=0} \nabla \cdot \vec{F} \ddots \vdots \cdots''', 8.8661, 1.5, 0.9997),
  (r'''\text{naïve café} + \sqrt[n]{x} \mathcal{O}(n \log n) \phantom{x} \mathllap{y} z''', 12.4078, 0.8492, 0.25),
  (r'''\underset{\theta}{\operatorname{arg\,max}} \; \prod\nolimits_{i=1}^n \hat{\theta}_{\text{MLE}}''', 8.5839, 1.1043, 0.9465),
  (r'''\begin{array}{l|r} \hline a & b \\[4pt] \hline \hline ccc & ddd \\ \hline \end{array}''', 4.8691, 1.815, 1.275),
  (r'''\mathfrak{g} \mathfrak{ABC xyz 123} + x_{\mathfrak{p}} + \frak{a b}''', 9.9337, 0.6914, 0.2823),
  (r'''a {\large b^2 + \frac{a}{b}} {\tiny c \kern1em d \kern1ex e} x_{\Large y}''', 6.7876, 1.3291, 0.8232),
  (r'''\Huge \sum_{i=1}^n \sqrt{x} \left( \frac{a}{b} \right) \small z''', 11.3522, 4.2518, 3.3981),
  (r'''\large \sqrt{\frac{a}{b}} + \sqrt[3]{x} \hat{x} \overbrace{ab}^c \binom{n}{k}''', 10.237, 2.1954, 1.0744),
  (r'''{\scriptsize \begin{pmatrix} a & b \\ c & d \end{pmatrix}} \footnotesize \int_0^1 f \LARGE \big( \text{ab }''', 7.305, 1.2, 0.7498),
  (r'''\text{a {\small b c} \Large d} \normalsize \huge x^{2^2}_1''', 5.5319, 2.1526, 0.5123),
  (r'''\sixptsize \sqrt{\begin{matrix} 1 \\ 2 \\ 3 \\ 4 \end{matrix}} \dfrac{a}{b} \boxed{x}''', 2.1936, 1.7348, 1.2927),
  (r'''{n \choose k} + {a \atop b} + {a \brace b} + {a \brack b} + {a+b \above{2pt} c}''', 13.7649, 1.7277, 0.95),
  (r'''\genfrac{(}{]}{0pt}{}{n}{k} \genfrac{}{}{}{1}{a}{b} \genfrac{[}{\}}{1.5pt}{0}{a}{b} \genfrac{\langle}{.}{.1em}{2}{a}{b} \genfrac..{0pt}3ab''', 5.641, 1.45, 0.9694),
  (r'''x^{n \choose k} \genfrac{\{}{\rangle}{4pt}{3}{a}{b}''', 3.157, 1.3078, 0.8222),
  (r'''\cancel{x} + \cancel{5y+2} + \bcancel{x} \xcancel{ab} \cancel{\frac{a}{b}} \sout{abc}''', 9.455, 1.1076, 0.686),
  (r'''\colorbox{yellow}{a $x^2$ b} \fcolorbox{red}{#eef}{$\frac{a}{b}$} \fbox{a} + x_{\fbox{a}} + \text{\colorbox{aqua}{q} b}''', 11.3588, 1.1141, 0.685),
  (r'''\rule{1em}{2pt} + \rule[-0.3em]{3mm}{1em} + \rule[1ex]{2em}{1ex} x_{\rule{1em}{1em}} \text{a\rule{1em}{1ex}}''', 9.4198, 0.862, 0.6552),
  (r'''\smash{\frac{a}{b}} + \smash[t]{\int_0^1} + \underline{\smash[b]{y}}''', 5.1401, 0.5834, 0.9119),
  (r'''\sqrt{\mathstrut a} + \sqrt{\mathstrut y} + \underbar{X y} \underbar{ab}''', 8.0836, 0.9839, 0.3944),
  (r'''\smash[b]{\frac{a}{b}} + \cancel{\smash{\frac{a}{b}}}''', 2.7604, 1.1076, 0.0833),
  (r'''\large \cancel{ab} \sout{x} \colorbox{red}{b} \rule{1em}{1ex}''', 4.423, 1.1933, 0.36),
  (r'''\bra{\phi} \ket{\psi} \braket{\phi | \psi} x \bra{a}^2''', 7.7905, 0.954, 0.25),
  (r'''\Bra{\frac{a}{b}} \Ket{\frac{a}{b}} \Braket{ \phi | \frac{\partial^2}{\partial t^2} | \psi }''', 9.4626, 1.4911, 0.95),
  (r'''\set{x | x<5} \Set{ x \in \mathbb{R} | \frac{x|y}{2} < 5 } \Set{x \| y} \Braket{a || b}''', 20.3889, 1.45, 0.95),
  (r'''\begin{array}{c:c|c} a & b & c \\ \hdashline d & e & f \\ \hline \hdashline \end{array}''', 4.5946, 1.575, 1.075),
  (r'''f = \begin{drcases} \frac{a}{b} & x \\ c & y \end{drcases} g''', 5.8778, 1.8668, 1.3668),
  (r'''\hat{\imath} + \jmath''', 1.9284, 0.6945, 0.1944),
];

const List<Sized> inLines = [
  (r'''\bar{x} = \frac{1}{n}\sum_{i=1}^{n} x_i''', 6.0045, 0.8451, 0.345),
  (r'''\sqrt{x} + \sqrt{\frac{a}{b}} + x^{\frac{1}{2}}''', 6.5723, 0.954, 0.3798),
  (r'''\binom{n}{k} \int_0^1 f \, dx''', 4.5919, 1.009, 0.3558),
  (r'''\begin{bmatrix} a & b \\ c & d \end{bmatrix}^{-1}''', 4.05, 1.654, 0.95),
  (r'''\left(\frac{a}{b}\right) \lim_{x \to 0} e^{\sqrt{x}} e^{\left(x\right)} \dfrac{a}{b}''', 8.4791, 1.1076, 0.686),
  (r'''R^2 = 1 - SS_{\text{res}} / SS_{\text{tot}}''', 9.1459, 0.8141, 0.25),
  (r'''\mu \pm 1.96 \sigma / \sqrt{n}''', 6.1436, 0.8003, 0.25),
  (r'''\sum_{i=1}^n \prod_i \bigcup \max_x''', 7.1223, 0.8043, 0.2997),
  (r'''\frac{\frac{a}{b}}{c} + \tbinom{n}{k} + \sqrt[3]{2}''', 5.8309, 1.0349, 0.35),
  (r'''x_{\frac{a}{b}} + x^{\sum_i} + \left[\frac{\frac{a}{b}}{c}\right]''', 6.8438, 1.15, 0.65),
  (r'''\overline{x}_i \underline{y} \overbrace{ab}^{c} \boxed{x}''', 4.4945, 1.8438, 0.3944),
];

void main() {
  for (final (isBlock, equations) in [(true, blocks), (false, inLines)]) {
    for (final (text, width, height, depth) in equations) {
      test('${isBlock ? 'block' : 'line'} $text', () {
        final box = joined(setEquation(readEquation(text), isBlock: isBlock).single);
        String near(double own, double theirs) => (own - theirs).abs() < 0.012 ? 'same' : '${own.toStringAsFixed(3)} not ${theirs.toStringAsFixed(3)}';
        expect([near(box.width, width), near(box.height, height), near(box.depth, depth)], ['same', 'same', 'same']);
      });
    }
  }
}
