//! What scikit-learn, SciPy, matplotlib and seaborn do: training, comparing and drawing.
//!
//! Each model of scikit-learn has a line in `MODELS`. Those that are missing choose by
//! themselves how they work, or need as many rounds as the data asks for.

use std::rc::Rc;

use super::arrays::array;
use super::builtin::{FEW, has};
use super::calls::{made, method};
use super::size::Size;
use super::value::{Given, Is, Object, Value};
use super::walk::{NS, Reader, Res};
use crate::complexity::Kind;

/// How the work of a model grows with its rows.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// `n`
    Each,
    /// `n log n`, as for a tree.
    Sort,
    /// `n²`
    Pairs,
    /// `n³`
    Cube,
}

/// The names, how training grows, the nanoseconds for each value, and the setting that
/// says how often all of that happens, with what it is without being set.
type Model = (&'static str, Way, f64, &'static str, f64);

const MODELS: &[Model] = &[
    (
        "LinearRegression Ridge RidgeCV BayesianRidge LinearDiscriminantAnalysis \
         QuadraticDiscriminantAnalysis TruncatedSVD PCA IncrementalPCA FactorAnalysis",
        Way::Each,
        30.0,
        "",
        1.0,
    ),
    (
        "Lasso ElasticNet LogisticRegression SGDClassifier SGDRegressor Perceptron LinearSVC \
         LinearSVR HuberRegressor PoissonRegressor PassiveAggressiveClassifier FastICA \
         RidgeClassifier GammaRegressor TweedieRegressor",
        Way::Each,
        5.0,
        "max_iter",
        100.0,
    ),
    (
        "KMeans MiniBatchKMeans BisectingKMeans GaussianMixture BayesianGaussianMixture NMF \
         LatentDirichletAllocation MLPClassifier MLPRegressor",
        Way::Each,
        20.0,
        "max_iter",
        100.0,
    ),
    (
        "GaussianNB MultinomialNB BernoulliNB ComplementNB CategoricalNB StandardScaler \
         MinMaxScaler MaxAbsScaler Normalizer Binarizer SimpleImputer LabelBinarizer \
         PolynomialFeatures VarianceThreshold DummyClassifier \
         DummyRegressor MissingIndicator SelectKBest SelectPercentile",
        Way::Each,
        10.0,
        "",
        1.0,
    ),
    (
        "LabelEncoder OrdinalEncoder OneHotEncoder TargetEncoder RobustScaler \
         QuantileTransformer PowerTransformer KBinsDiscretizer IsotonicRegression",
        Way::Sort,
        15.0,
        "",
        1.0,
    ),
    (
        "TfidfVectorizer CountVectorizer HashingVectorizer TfidfTransformer FeatureHasher \
         DictVectorizer",
        Way::Each,
        5_000.0,
        "",
        1.0,
    ),
    (
        "DecisionTreeClassifier DecisionTreeRegressor ExtraTreeClassifier ExtraTreeRegressor",
        Way::Sort,
        15.0,
        "",
        1.0,
    ),
    (
        "RandomForestClassifier RandomForestRegressor ExtraTreesClassifier ExtraTreesRegressor \
         GradientBoostingClassifier GradientBoostingRegressor AdaBoostClassifier \
         AdaBoostRegressor",
        Way::Sort,
        10.0,
        "n_estimators",
        100.0,
    ),
    (
        "HistGradientBoostingClassifier HistGradientBoostingRegressor",
        Way::Each,
        10.0,
        "max_iter",
        100.0,
    ),
    // Each tree gets 256 rows, however many there are.
    ("IsolationForest", Way::Each, 200.0, "n_estimators", 100.0),
    (
        "AgglomerativeClustering FeatureAgglomeration",
        Way::Pairs,
        10.0,
        "",
        1.0,
    ),
    (
        "GaussianProcessRegressor GaussianProcessClassifier KernelRidge",
        Way::Cube,
        1.0,
        "",
        1.0,
    ),
];

const METRICS: &str = "accuracy_score mean_squared_error mean_absolute_error r2_score \
    root_mean_squared_error f1_score precision_score recall_score log_loss \
    balanced_accuracy_score median_absolute_error max_error \
    mean_absolute_percentage_error explained_variance_score matthews_corrcoef fbeta_score \
    precision_recall_fscore_support cohen_kappa_score brier_score_loss zero_one_loss \
    calinski_harabasz_score davies_bouldin_score adjusted_rand_score \
    normalized_mutual_info_score mean_squared_log_error hamming_loss jaccard_score \
    mean_pinball_loss homogeneity_score";

const SORTED_METRICS: &str = "roc_auc_score roc_curve precision_recall_curve auc \
    average_precision_score top_k_accuracy_score";

const PAIRWISE: &str = "pairwise_distances cosine_similarity euclidean_distances \
    manhattan_distances cosine_distances linear_kernel rbf_kernel polynomial_kernel \
    pairwise_kernels sigmoid_kernel haversine_distances";

/// Functions of SciPy that go through the data a few times.
const LINEAR: &str = "stats.pearsonr stats.ttest_ind stats.ttest_rel stats.ttest_1samp stats.zscore \
    stats.describe stats.skew stats.kurtosis stats.chi2_contingency stats.chisquare \
    stats.linregress stats.f_oneway stats.sem stats.gmean stats.hmean stats.bartlett \
    stats.normaltest stats.jarque_bera stats.tmean stats.tstd stats.norm.fit stats.entropy \
    stats.variation stats.moment stats.norm.cdf stats.norm.pdf stats.norm.ppf stats.norm.sf \
    stats.t.cdf stats.t.ppf stats.t.sf stats.chi2.cdf stats.chi2.ppf stats.chi2.sf \
    signal.savgol_filter signal.lfilter signal.filtfilt signal.sosfilt signal.sosfiltfilt \
    signal.find_peaks signal.detrend signal.medfilt \
    integrate.trapezoid integrate.simpson integrate.cumulative_trapezoid \
    ndimage.gaussian_filter ndimage.uniform_filter ndimage.uniform_filter1d \
    ndimage.gaussian_filter1d ndimage.median_filter ndimage.convolve \
    special.expit special.logit special.erf special.gammaln special.softmax special.logsumexp \
    stats.trim_mean stats.boxcox stats.iqr cluster.vq.whiten \
    signal.welch interpolate.CubicSpline interpolate.PchipInterpolator \
    interpolate.make_interp_spline interpolate.Akima1DInterpolator";

const SORTED: &str = "stats.spearmanr stats.kendalltau stats.rankdata stats.mannwhitneyu \
    stats.wilcoxon stats.kruskal stats.ks_2samp stats.kstest stats.shapiro \
    stats.median_abs_deviation stats.levene stats.anderson stats.friedmanchisquare \
    stats.wasserstein_distance stats.energy_distance signal.fftconvolve \
    \
    interpolate.interp1d \
    \
";

/// What draws one thing for each value that it gets.
const DRAWS: &str = "plot scatter hist hist2d hexbin fill_between fill_betweenx step loglog semilogx \
    semilogy errorbar stackplot imshow pcolormesh contour contourf matshow pcolor boxplot \
    violinplot eventplot stem broken_barh vlines hlines plot_date ecdf quiver spy \
    bar_label stairs fill";

/// Of these, each is a shape of its own.
const SHAPES: &str = "bar barh pie text annotate table add_patch set_xticks set_yticks \
    set_xticklabels set_yticklabels xticks yticks axvline axhline axvspan axhspan legend \
    set_ticks set_ticklabels set_xlim";

/// What puts a limit, a line or a word at one place.
const PLACES: &str = "xlim ylim set_xlim set_ylim set_ybound set_xbound title set_title suptitle \
    xlabel ylabel set_xlabel set_ylabel axline set";

/// These can compare all points with all others.
const UNCLEAR: &str = "tripcolor tricontour tricontourf triplot plot_trisurf streamplot acorr xcorr \
    sankey swarmplot clustermap animation FuncAnimation cohere csd";

const SEABORN: &str = "lineplot scatterplot histplot barplot boxplot violinplot kdeplot countplot \
    heatmap stripplot pointplot regplot residplot ecdfplot rugplot boxenplot relplot displot \
    catplot jointplot pairplot lmplot";

/// The lists above, with the groups of `arguments.txt` that their names are in.
#[cfg(test)]
pub(super) const LISTS: &[(&str, &str)] = &[
    ("sklearn", METRICS),
    ("sklearn", SORTED_METRICS),
    ("sklearn", PAIRWISE),
    ("scipy", LINEAR),
    ("scipy", SORTED),
    ("seaborn", SEABORN),
];

impl Reader<'_> {
    pub fn draw(&mut self, size: &Size, each: f64) {
        self.charge(Kind::Draw, &size.scaled(each * NS), None);
    }

    pub fn call_models(&mut self, path: &str, given: &Given) -> Res<Value> {
        let (package, rest) = path.split_once('.').unwrap_or((path, ""));
        let name = path.rsplit('.').next().unwrap_or(path);
        match package {
            "sklearn" => self.call_sklearn(path, name, given),
            "scipy" => self.call_scipy(rest, given),
            "seaborn" => self.call_seaborn(name, given),
            _ => self.call_drawing(name, given),
        }
    }

    // scikit-learn

    fn call_sklearn(&mut self, path: &str, name: &str, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned().unwrap_or(Value::None);
        if let Some(model) = MODELS.iter().find(|(names, ..)| has(names, name)) {
            let times = match given.named(model.3).cloned() {
                Some(Value::None) | None => Size::of(model.4),
                Some(times) => self.as_number(&times),
            };
            // Each row is compared with each cluster, as often as it starts again.
            let clusters = given.named("n_clusters").or(given.named("n_components"));
            let few = clusters.and_then(Value::exact);
            let is_cluster = name.contains("KMeans") || name.contains("Mixture");
            let starts = given.number(9, "n_init").unwrap_or(1.0).max(1.0);
            let times = match few.filter(|_| is_cluster) {
                Some(few) => times.scaled(few.max(1.0) / 8.0 * starts),
                None => times.scaled(starts),
            };
            let kept = few.filter(|few| *few >= 1.0).map(Value::exactly);
            let parts = kept.into_iter().collect();
            return Ok(made(&format!("sklearn.{name}"), parts, times));
        }
        let steps = |reader: &Self, value: &Value| -> Vec<Value> {
            let all = match value {
                Value::Cell(cell) => reader.cells[*cell].fixed.clone().unwrap_or_default(),
                Value::Tuple(all) => all.to_vec(),
                _ => Vec::new(),
            };
            let step = |one: Value| match &one {
                Value::Tuple(parts) => parts.get(1).cloned().unwrap_or(one.clone()),
                _ => one,
            };
            all.into_iter().map(step).collect()
        };
        Ok(match name {
            "Pipeline" | "ColumnTransformer" | "FeatureUnion" | "VotingClassifier"
            | "VotingRegressor" => {
                let parts = steps(self, &first);
                if parts.is_empty() {
                    return self.stop_at_call(name);
                }
                made("sklearn.Pipeline", parts, Size::one())
            }
            "make_pipeline" | "make_union" | "make_column_transformer" => {
                let parts = given.all.iter().map(|one| match one {
                    Value::Tuple(parts) => parts.first().cloned().unwrap_or(Value::None),
                    one => one.clone(),
                });
                made("sklearn.Pipeline", parts.collect(), Size::one())
            }
            "GridSearchCV" | "RandomizedSearchCV" => {
                let folds = self.folds(name, given)?;
                let is_random = name.starts_with("Random");
                let of = given.all.get(1).cloned().unwrap_or(Value::None);
                // With numbers that grow in it, each try could be another kind of work.
                if !is_random && !self.is_fixed(&of, 0) {
                    return self.stop_at_call(name);
                }
                let tries = match (is_random, given.named("n_iter")) {
                    (true, None) => Some(10.0),
                    (true, Some(tries)) => tries.exact(),
                    (false, _) => self.tries_in(&of),
                };
                let Some(tries) = tries else {
                    return self.stop_at_call(name);
                };
                let times = folds.scaled(tries).plus(&Size::one());
                made("sklearn.Pipeline", vec![first], times)
            }
            "CalibratedClassifierCV"
            | "MultiOutputRegressor"
            | "TransformedTargetRegressor"
            | "BaggingClassifier"
            | "BaggingRegressor" => {
                if !matches!(first, Value::Object(_)) {
                    return self.stop_at_call(name);
                }
                let times = match name {
                    "CalibratedClassifierCV" => self.folds(name, given)?,
                    "TransformedTargetRegressor" => Size::one(),
                    "MultiOutputRegressor" => Size::of(5.0),
                    _ => match given.named("n_estimators").cloned() {
                        Some(times) => self.as_number(&times),
                        None => Size::of(10.0),
                    },
                };
                made("sklearn.Pipeline", vec![first], times)
            }
            "train_test_split" => {
                let mut parts = Vec::new();
                for value in &given.all {
                    let size = self.size(value).unwrap_or_else(Size::one);
                    self.charge(Kind::Compute, &size.scaled(30.0 * NS), None);
                    // A share of the rows, or so many of them.
                    let mut part = |name: &str| {
                        let own = given
                            .named(name)
                            .filter(|one| !matches!(one, Value::None))?;
                        Some(match own.exact() {
                            Some(share) if share < 1.0 => size.scaled(share),
                            _ => {
                                let count = self.as_number(own);
                                self.smaller(&self.symbols.amount(&count), &size)
                            }
                        })
                    };
                    let (test, train) = (part("test_size"), part("train_size"));
                    let less = |reader: &Self, one: &Size| reader.symbols.amount(&size.minus(one));
                    let (train, test) = match (train, test) {
                        (Some(train), Some(test)) => (train, test),
                        (Some(train), None) => (train.clone(), less(self, &train)),
                        (None, Some(test)) => (less(self, &test), test),
                        (None, None) => (size.scaled(0.75), size.scaled(0.25)),
                    };
                    parts.push(self.with_size(value, &train));
                    parts.push(self.with_size(value, &test));
                }
                Value::Tuple(parts.into())
            }
            "KFold"
            | "StratifiedKFold"
            | "TimeSeriesSplit"
            | "ShuffleSplit"
            | "GroupKFold"
            | "StratifiedShuffleSplit" => {
                let folds = match given.named("n_splits").cloned() {
                    Some(folds) => self.as_number(&folds),
                    None if name.contains("Shuffle") => Size::of(10.0),
                    None => Size::of(5.0),
                };
                made("sklearn.KFold", Vec::new(), folds)
            }
            "cross_val_score" | "cross_validate" | "cross_val_predict" => {
                let Value::Object(model) = &first else {
                    return self.stop_at_call(name);
                };
                let folds = self.folds(name, given)?;
                let data = given.named("X").into_iter().chain(given.named("y"));
                let data = Given {
                    all: data.cloned().collect(),
                    ..Given::default()
                };
                let start = self.charges.len();
                self.call_on_object(model, "fit", &data)?;
                let first = data.all.first().cloned().unwrap_or(Value::None);
                self.call_on_object(model, "predict", &Given::of(first))?;
                for charge in &mut self.charges[start..] {
                    charge.size = self.symbols.times(&charge.size, &folds);
                }
                match name {
                    "cross_val_predict" => {
                        let rows = self.rows_in(&data);
                        array(vec![rows])
                    }
                    _ => array(vec![folds]),
                }
            }
            "silhouette_score" | "silhouette_samples" => {
                let mut shape = self.shape_of(&first).unwrap_or_default();
                let sample = given.named("sample_size");
                if let Some(sample) = sample.filter(|one| !matches!(one, Value::None)).cloned()
                    && let Some(rows) = shape.first().cloned()
                {
                    let sample = self.as_number(&sample);
                    shape[0] = self.smaller(&sample, &rows);
                }
                self.compare_all(&shape, &shape, 2.0);
                match name {
                    "silhouette_score" => Value::VALUE,
                    _ => array(shape.first().cloned().into_iter().collect()),
                }
            }
            "resample" | "shuffle" => {
                self.through(given, 15.0, Kind::Compute);
                let count = given.named("n_samples");
                let count = count.filter(|one| !matches!(one, Value::None)).cloned();
                let count = count.map(|count| self.as_number(&count));
                let mut all = Vec::new();
                for one in &given.all {
                    all.push(match &count {
                        Some(count) => self.with_size(one, count),
                        None => one.clone(),
                    });
                }
                match all.len() {
                    1 => all.remove(0),
                    _ => Value::Tuple(all.into()),
                }
            }
            "scale" | "minmax_scale" | "normalize" | "robust_scale" => {
                self.through(given, 15.0, Kind::Compute);
                first
            }
            "clone" => first,
            "set_config" | "config_context" | "make_scorer" => Value::VALUE,
            // As many rows and columns as there are different values.
            "confusion_matrix" | "classification_report" => {
                self.through(given, 30.0, Kind::Compute);
                self.unknown_large(name)
            }
            "make_classification" | "make_regression" | "make_blobs" | "make_moons" => {
                let count = match given.get(0, "n_samples").cloned() {
                    Some(count) => self.as_number(&count),
                    None => Size::of(100.0),
                };
                let rows = array(vec![count.clone(), Size::of(FEW)]);
                self.charge(Kind::Compute, &count.scaled(500.0 * NS), None);
                Value::Tuple([rows, array(vec![count])].into())
            }
            "load_iris" | "load_digits" | "load_wine" | "load_diabetes" | "load_breast_cancer" => {
                Value::VALUE
            }
            _ if has(PAIRWISE, name) => {
                let one = self.shape_of(&first).unwrap_or_default();
                let other = given.named("Y").cloned();
                let other = match other {
                    Some(other) if !matches!(other, Value::None) => {
                        self.shape_of(&other).unwrap_or_default()
                    }
                    _ => one.clone(),
                };
                self.compare_all(&one, &other, 1.0);
                let rows = |shape: Vec<Size>| shape.first().cloned().unwrap_or_else(Size::one);
                array(vec![rows(one), rows(other)])
            }
            _ if has(METRICS, name) => {
                self.through(given, 30.0, Kind::Compute);
                Value::VALUE
            }
            _ if has(SORTED_METRICS, name) => {
                let size = self.size(&first).unwrap_or_else(Size::one);
                self.sort(&size, 20.0, None);
                let line = array(vec![size.scaled(0.5)]);
                match name {
                    "roc_curve" | "precision_recall_curve" => {
                        Value::Tuple([line.clone(), line.clone(), line].into())
                    }
                    _ => Value::VALUE,
                }
            }
            _ => return self.call_unknown(&Value::known(path), path, given),
        })
    }

    /// How often a model is trained to check it.
    fn folds(&mut self, name: &str, given: &Given) -> Res<Size> {
        match given.named("cv").cloned() {
            None | Some(Value::None) => Ok(Size::of(5.0)),
            Some(cv @ Value::Number(_)) => Ok(self.as_number(&cv)),
            Some(Value::Object(cv)) if &*cv.path == "sklearn.KFold" => Ok(cv.times.clone()),
            Some(_) => self.stop_at_call(name),
        }
    }

    /// How many ways there are to choose one of each setting.
    fn tries_in(&mut self, grid: &Value) -> Option<f64> {
        let Value::Cell(cell) = grid else {
            return None;
        };
        let found = self.cells[*cell].clone();
        if found.is == Is::List {
            // Several grids.
            let all = found.fixed?;
            let each = all.iter().map(|one| match one {
                Value::Cell(inner) if self.cells[*inner].is == Is::Dict => self.tries_in(one),
                _ => None,
            });
            return each.sum();
        }
        let mut tries = 1.0;
        for value in found.fields.values() {
            tries *= self.size(value)?.number()?;
        }
        found.key.is_none().then_some(tries)
    }

    /// All rows of one with all rows of the other.
    fn compare_all(&mut self, one: &[Size], other: &[Size], each: f64) {
        let columns = one.get(1).cloned().unwrap_or_else(Size::one);
        let first = |shape: &[Size]| shape.first().cloned().unwrap_or_else(Size::one);
        let pairs = self.symbols.times(&first(one), &first(other));
        let all = self.symbols.times(&pairs, &columns);
        self.charge(Kind::Pairs, &all.scaled(each * NS), None);
    }

    fn rows_in(&mut self, given: &Given) -> Size {
        let first = given.all.first().or_else(|| given.every().next()).cloned();
        first
            .and_then(|first| self.size(&first))
            .unwrap_or_else(Size::one)
    }

    fn call_on_model(&mut self, of: &Rc<Object>, name: &str, given: &Given) -> Res<Value> {
        let class = of
            .path
            .strip_prefix("sklearn.")
            .unwrap_or(&of.path)
            .to_owned();
        let Some(given) = &self.fitting("model", name, given)? else {
            return self.stop_at_call(name);
        };
        let data = given.all.first().cloned().unwrap_or(Value::None);
        let data = self.finished(data)?;
        let shape = self.shape_of(&data);
        if shape.is_none() && self.is_large(&data) {
            return self.stop_at_call(name);
        }
        let shape = shape.unwrap_or_default();
        let rows = shape.first().cloned().unwrap_or_else(Size::one);
        let columns = shape.get(1).cloned().unwrap_or_else(Size::one);
        let is_text = has("TfidfVectorizer CountVectorizer HashingVectorizer", &class);
        let kept = match name {
            "transform" | "fit_transform" => {
                let few = of.parts.first().and_then(Value::exact);
                let few = few.filter(|_| class != "Pipeline");
                array(match (is_text, few) {
                    // Most of it is empty, and only the rest takes work.
                    (true, _) => vec![rows.clone(), Size::of(50.0)],
                    (_, Some(few)) => vec![rows.clone(), Size::of(few)],
                    _ if shape.len() < 2 => vec![rows.clone()],
                    _ => vec![rows.clone(), columns.clone()],
                })
            }
            "predict_proba" | "decision_function" => array(vec![rows.clone(), Size::of(2.0)]),
            "score" => Value::VALUE,
            _ => array(vec![rows.clone()]),
        };
        if class == "Pipeline" {
            let start = self.charges.len();
            for part in &of.parts {
                match part {
                    Value::Object(part) => {
                        self.call_on_object(part, name, given)?;
                    }
                    Value::Text(..) | Value::None => {}
                    _ => return self.stop_at_call(name),
                }
            }
            if name.starts_with("fit") {
                for charge in &mut self.charges[start..] {
                    charge.size = self.symbols.times(&charge.size, &of.times);
                }
            }
            return Ok(if name == "fit" {
                Value::Object(of.clone())
            } else {
                kept
            });
        }
        let Some(model) = MODELS.iter().find(|(names, ..)| has(names, &class)) else {
            return self.stop_at_call(name);
        };
        let all = self.symbols.times(&rows, &columns);
        let is_fit = name.starts_with("fit") || name == "partial_fit";
        let work = match (is_fit, model.1) {
            (true, Way::Each) => all.clone(),
            (true, Way::Sort) => all.with_log(),
            (true, Way::Pairs) => self.symbols.times(&all, &rows),
            (true, Way::Cube) => {
                let pairs = self.symbols.times(&rows, &rows);
                self.symbols.times(&pairs, &rows)
            }
            // It compares with everything that it learned from.
            (false, Way::Cube | Way::Pairs) => {
                let learned = of.fed.borrow().clone();
                self.symbols.times(&all, &learned)
            }
            (false, _) => all.clone(),
        };
        let times = match (is_fit, model.4 > 1.0) {
            (true, _) => of.times.clone(),
            // Each tree says something about each row.
            (false, true) if model.1 == Way::Sort => of.times.scaled(5.0),
            _ => Size::one(),
        };
        let work = self.symbols.times(&work, &times);
        let kind = if is_fit { Kind::Fit } else { Kind::Compute };
        self.charge(kind, &work.scaled(model.2 * NS), None);
        self.work(1e6 * NS);
        if is_fit {
            *of.fed.borrow_mut() = rows;
        }
        Ok(match name {
            "fit" | "partial_fit" => Value::Object(of.clone()),
            _ => kept,
        })
    }

    // Everything that a package made

    pub fn call_on_object(&mut self, of: &Rc<Object>, name: &str, given: &Given) -> Res<Value> {
        let (package, _) = of.path.split_once('.').unwrap_or((&of.path, ""));
        match package {
            "matplotlib" => self.call_drawing(name.rsplit('.').next().unwrap_or(name), given),
            "sklearn" if &*of.path == "sklearn.KFold" => {
                let Some(given) = &self.fitting("folds", name, given)? else {
                    return self.stop_at_call(name);
                };
                if name == "get_n_splits" {
                    return Ok(Value::number(of.times.clone()));
                }
                let rows = self.rows_in(given);
                let Some(test) = rows.over(&of.times) else {
                    return self.stop_at_call(name);
                };
                let train = self.symbols.amount(&rows.minus(&test));
                let pair = [array(vec![train]), array(vec![test])];
                Ok(Value::items(
                    of.times.clone(),
                    Value::Tuple(pair.into()),
                    None,
                ))
            }
            "sklearn" => match name {
                "fit" | "predict" | "transform" | "fit_transform" | "fit_predict"
                | "predict_proba" | "score" | "decision_function" | "inverse_transform"
                | "partial_fit" | "predict_log_proba" | "score_samples" => {
                    self.call_on_model(of, name, given)
                }
                "get_params" | "get_feature_names_out" | "set_output" => {
                    Ok(if name.starts_with("set") {
                        Value::Object(of.clone())
                    } else {
                        Value::VALUE
                    })
                }
                _ => self.stop_at_call(name),
            },
            "scipy" => match (&*of.path, name) {
                ("scipy.cKDTree", "query") => {
                    let Some(given) = &self.fitting("tree", name, given)? else {
                        return self.stop_at_call(name);
                    };
                    let points = given.all.first().cloned().unwrap_or(Value::None);
                    let shape = self.shape_of(&points).unwrap_or_default();
                    let rows = match shape.len() {
                        0 | 1 => Size::one(),
                        _ => shape[0].clone(),
                    };
                    let learned = of.fed.borrow().clone();
                    let work = self.symbols.times(&rows, &learned.log_of());
                    self.charge(Kind::Compute, &work.scaled(200.0 * NS), None);
                    let part = array(vec![rows]);
                    Ok(Value::Tuple([part.clone(), part].into()))
                }
                _ => self.stop_at_call(name),
            },
            "csv" => {
                let given = Given {
                    all: given.all.clone(),
                    ..Given::default()
                };
                self.through(&given, 60.0, Kind::Save);
                match name {
                    "writerow" | "writerows" | "writeheader" => Ok(Value::None),
                    _ => self.stop_at_call(name),
                }
            }
            _ => self.call_on_standard(of, name, given),
        }
    }

    pub fn object_member(&mut self, of: &Rc<Object>, name: &str) -> Value {
        let whole = Value::Object(of.clone());
        match (&*of.path, name) {
            (path, _) if path.starts_with("matplotlib") => method(&whole, name),
            ("sklearn.Pipeline", "best_estimator_") => match of.parts.first() {
                Some(one) => one.clone(),
                None => whole,
            },
            (path, "labels_" | "embedding_") if path.starts_with("sklearn") => {
                array(vec![of.fed.borrow().clone()])
            }
            (path, _) if path.starts_with("sklearn") && name.ends_with('_') => {
                array(vec![Size::of(FEW)])
            }
            _ => method(&whole, name),
        }
    }

    // SciPy

    fn call_scipy(&mut self, path: &str, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned().unwrap_or(Value::None);
        let name = path.rsplit('.').next().unwrap_or(path);
        if path.starts_with("linalg.") || path.starts_with("fft.") {
            return self.call_numpy(path, given);
        }
        // `lfilter(b, a, x)`
        let first = match name {
            "lfilter" | "filtfilt" | "sosfilt" | "sosfiltfilt" => {
                given.named("x").cloned().unwrap_or(Value::None)
            }
            _ => first,
        };
        let shape = self.shape_of(&first).unwrap_or_default();
        let rows = shape.first().cloned().unwrap_or_else(Size::one);
        let all = self.volume(&first);
        Ok(match path {
            "spatial.distance.cdist" => {
                let other = given.all.get(1).cloned().unwrap_or(Value::None);
                let other = self.shape_of(&other).unwrap_or_default();
                self.compare_all(&shape, &other, 1.5);
                let other = other.first().cloned().unwrap_or_else(Size::one);
                array(vec![rows, other])
            }
            "spatial.distance.pdist" => {
                self.compare_all(&shape, &shape, 0.75);
                array(vec![self.symbols.times(&rows, &rows).scaled(0.5)])
            }
            _ if path.starts_with("spatial.distance.") => {
                self.through(given, 5.0, Kind::Compute);
                Value::VALUE
            }
            "cluster.hierarchy.linkage" => {
                self.compare_all(&shape, &shape, 5.0);
                if shape.len() < 2 {
                    // All distances, which are as many as there are pairs.
                    return self.stop_at_call(name);
                }
                array(vec![rows, Size::of(4.0)])
            }
            "cluster.hierarchy.fcluster" => {
                self.charge(Kind::Compute, &rows.scaled(50.0 * NS), None);
                array(vec![rows])
            }
            "spatial.cKDTree" | "spatial.KDTree" => {
                self.sort(&all, 20.0, None);
                let tree = made("scipy.cKDTree", Vec::new(), Size::one());
                if let Value::Object(tree) = &tree {
                    *tree.fed.borrow_mut() = rows;
                }
                tree
            }
            "optimize.curve_fit"
            | "optimize.minimize"
            | "optimize.minimize_scalar"
            | "optimize.least_squares"
            | "optimize.brentq"
            | "optimize.root_scalar"
            | "integrate.quad" => {
                /// They stop when they are exact enough. That takes about as long for a
                /// few rows as for many.
                const CALLS: f64 = 100.0;
                let start = given.all.get(1).cloned().unwrap_or(Value::None);
                let is_fit = name == "curve_fit";
                if !is_fit && self.is_large(&start) {
                    return self.stop_at_call(name);
                }
                self.charge(Kind::Fit, &Size::of(CALLS * 20_000.0 * NS), None);
                let mut own = self.packed(given.named("args"), None)?;
                if own.all.is_empty() {
                    own.all = vec![Value::VALUE; 12];
                }
                // Of these, the second one is where to look, and no first try.
                let is_plain =
                    matches!(name, "minimize_scalar" | "brentq" | "quad" | "root_scalar");
                own.all
                    .insert(0, if is_plain { Value::VALUE } else { start });
                self.each_call(&Size::of(CALLS), None, &first, &own)?;
                match name {
                    "curve_fit" => {
                        self.through(given, CALLS, Kind::Fit);
                        let few = || Size::of(FEW);
                        Value::Tuple([array(vec![few()]), array(vec![few(), few()])].into())
                    }
                    "quad" => Value::Tuple([Value::VALUE, Value::VALUE].into()),
                    _ => Value::VALUE,
                }
            }
            _ if has(LINEAR, path) => {
                self.through(given, 30.0, Kind::Compute);
                match path.split_once('.') {
                    Some(("signal", "find_peaks")) => {
                        Value::Tuple([array(vec![rows.scaled(0.3)]), Value::VALUE].into())
                    }
                    Some(("signal", "welch")) => {
                        let part = array(vec![Size::of(129.0)]);
                        Value::Tuple([part.clone(), part].into())
                    }
                    Some(("special", "logsumexp")) => Value::VALUE,
                    Some(("stats", "boxcox")) => Value::Tuple([array(shape), Value::VALUE].into()),
                    Some(("interpolate", _)) => Value::known("numpy.exp"),
                    Some(("signal" | "ndimage" | "special" | "cluster", _))
                    | Some(("integrate", "cumulative_trapezoid"))
                    | Some((
                        "stats",
                        "zscore" | "norm.cdf" | "norm.pdf" | "norm.ppf" | "norm.sf" | "t.cdf"
                        | "t.ppf" | "t.sf" | "chi2.cdf" | "chi2.ppf" | "chi2.sf",
                    )) => {
                        if shape.is_empty() {
                            Value::VALUE
                        } else {
                            array(shape)
                        }
                    }
                    _ => Value::VALUE,
                }
            }
            _ if has(SORTED, path) => {
                self.sort(&all, 20.0, None);
                match path.split_once('.') {
                    Some(("signal", _)) | Some(("stats", "rankdata")) => array(shape),
                    // They give a function.
                    Some(("interpolate", _)) => Value::known("numpy.exp"),
                    _ => Value::VALUE,
                }
            }
            _ => {
                let path = format!("scipy.{path}");
                return self.call_unknown(&Value::known(&path), &path, given);
            }
        })
    }

    // Drawing

    fn call_seaborn(&mut self, name: &str, given: &Given) -> Res<Value> {
        if has(
            "set_theme set_style set_palette set_context despine color_palette set axes_style",
            name,
        ) {
            return Ok(Value::object("matplotlib"));
        }
        let Some(given) = &self.fitting("seaborn", name, given)? else {
            return self.stop_at_call(name);
        };
        if !has(SEABORN, name) {
            return self.stop_at_call(name);
        }
        let mut most = Size::one();
        for value in given.every().cloned().collect::<Vec<_>>() {
            let all = self.volume(&value);
            most = self.larger(&all, &most);
        }
        // It draws a thousand samples of the data to show how sure a line is.
        let is_often = has("regplot lmplot barplot pointplot lineplot", name);
        self.draw(&most, if is_often { 8_000.0 } else { 2_000.0 });
        Ok(Value::object("matplotlib"))
    }

    fn call_drawing(&mut self, name: &str, given: &Given) -> Res<Value> {
        let whole = Value::object("matplotlib");
        // Making the picture takes much longer than what is in it.
        let fixed = match name {
            "savefig" | "show" | "print_figure" => 1.1e8,
            "subplots" | "figure" | "subplot" | "add_subplot" | "tight_layout" => 2e7,
            "use" | "rcParams" | "update" | "close" => 0.0,
            _ => 1e5,
        };
        self.charge(Kind::Draw, &Size::of(fixed * NS), None);
        if has(UNCLEAR, name) {
            return self.stop_at_call(name);
        }
        let fitting = self.fitting("drawing", name, given)?;
        let given = fitting.as_ref().unwrap_or(given);
        let lists = [DRAWS, SHAPES, PLACES];
        let is_known = fitting.is_some() || lists.iter().any(|list| has(list, name));
        let mut all = Size::default();
        for value in given.every().cloned().collect::<Vec<_>>() {
            if !is_known && self.depends(&value, 0) && !self.is_large(&value) {
                return self.stop_at_call(name);
            }
            if let Value::Function(_) = value {
                return self.stop_at_call(name);
            }
            let value = self.finished(value)?;
            if self.is_large(&value) {
                if let Value::Unknown(_) = value {
                    return self.stop_at_call(name);
                }
                all = all.plus(&self.volume(&value));
            }
        }
        if self.symbols.is_large(&all) {
            let each = match name {
                _ if has(SHAPES, name) => 1e5,
                "scatter" | "errorbar" | "stem" | "eventplot" | "vlines" | "hlines" => 1_000.0,
                _ if has(DRAWS, name) => 100.0,
                "savefig" | "set_title" | "title" | "set_xlabel" | "set_ylabel" => 1.0,
                _ => return self.stop_at_call(name),
            };
            self.draw(&all, each);
        }
        Ok(match name {
            "subplots" => Value::Tuple([whole.clone(), whole].into()),
            "hist" => Value::Tuple([Value::VALUE, Value::VALUE, whole].into()),
            "get_figure" | "gca" | "gcf" => whole,
            "get_legend_handles_labels" => {
                let few = self.cell(Is::List, Size::of(3.0), Some(Value::VALUE));
                Value::Tuple([few.clone(), few].into())
            }
            _ => whole,
        })
    }
}
