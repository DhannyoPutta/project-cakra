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
         PolynomialFeatures VarianceThreshold FunctionTransformer DummyClassifier \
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
    root_mean_squared_error confusion_matrix f1_score precision_score recall_score log_loss \
    classification_report balanced_accuracy_score median_absolute_error max_error \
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
    signal.savgol_filter signal.lfilter signal.filtfilt signal.sosfilt signal.sosfiltfilt \
    signal.find_peaks signal.detrend signal.decimate signal.argrelextrema signal.medfilt \
    integrate.trapezoid integrate.simpson integrate.cumulative_trapezoid \
    ndimage.gaussian_filter ndimage.uniform_filter ndimage.uniform_filter1d \
    ndimage.gaussian_filter1d ndimage.median_filter ndimage.convolve ndimage.label \
    special.expit special.logit special.erf special.gammaln special.softmax special.logsumexp \
    stats.winsorize stats.trim_mean stats.boxcox stats.iqr cluster.vq.whiten";

const SORTED: &str = "stats.spearmanr stats.kendalltau stats.rankdata stats.mannwhitneyu \
    stats.wilcoxon stats.kruskal stats.ks_2samp stats.kstest stats.shapiro stats.mode \
    stats.median_abs_deviation stats.levene stats.anderson stats.friedmanchisquare \
    stats.wasserstein_distance stats.energy_distance stats.probplot signal.fftconvolve \
    signal.hilbert signal.periodogram signal.welch signal.spectrogram signal.stft signal.resample \
    interpolate.interp1d interpolate.CubicSpline interpolate.PchipInterpolator \
    interpolate.make_interp_spline interpolate.UnivariateSpline interpolate.splrep \
    interpolate.Akima1DInterpolator";

/// What draws one thing for each value that it gets.
const DRAWS: &str = "plot scatter hist hist2d hexbin fill_between fill_betweenx step loglog semilogx \
    semilogy errorbar stackplot imshow pcolormesh contour contourf matshow pcolor boxplot \
    violinplot eventplot stem broken_barh vlines hlines plot_date specgram psd ecdf quiver spy \
    bar_label stairs fill";

/// Of these, each is a shape of its own.
const SHAPES: &str = "bar barh pie text annotate table add_patch set_xticks set_yticks \
    set_xticklabels set_yticklabels xticks yticks axvline axhline axvspan axhspan legend \
    set_ticks set_ticklabels set_xlim";

/// These can compare all points with all others.
const UNCLEAR: &str = "tripcolor tricontour tricontourf triplot plot_trisurf streamplot acorr xcorr \
    sankey swarmplot clustermap animation FuncAnimation cohere csd";

const SEABORN: &str = "lineplot scatterplot histplot barplot boxplot violinplot kdeplot countplot \
    heatmap stripplot pointplot regplot residplot ecdfplot rugplot boxenplot relplot displot \
    catplot jointplot pairplot lmplot FacetGrid";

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
                Some(times) => self.as_number(&times),
                None => Size::of(model.4),
            };
            return Ok(made(&format!("sklearn.{name}"), Vec::new(), times));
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
                let all = given.all.first().or_else(|| given.every().next());
                let parts = steps(self, &all.cloned().unwrap_or(Value::None));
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
                let folds = given.number(9, "cv").unwrap_or(5.0);
                let grid = given
                    .get(1, "param_grid")
                    .or(given.named("param_distributions"));
                let tries = match (given.number(2, "n_iter"), grid) {
                    (Some(tries), _) if name.starts_with("Random") => tries,
                    (_, Some(Value::Cell(cell))) if name.starts_with("Grid") => {
                        let mut tries = 1.0;
                        for value in self.cells[*cell].fields.clone().values() {
                            let size = self.size(value).and_then(|size| size.number());
                            let Some(size) = size else {
                                return self.stop_at_call(name);
                            };
                            tries *= size;
                        }
                        tries
                    }
                    _ if name.starts_with("Random") => 10.0,
                    _ => return self.stop_at_call(name),
                };
                made(
                    "sklearn.Pipeline",
                    vec![first],
                    Size::of(tries * folds + 1.0),
                )
            }
            "CalibratedClassifierCV"
            | "OneVsRestClassifier"
            | "MultiOutputRegressor"
            | "TransformedTargetRegressor"
            | "BaggingClassifier"
            | "BaggingRegressor" => {
                let times = given.number(9, "n_estimators").unwrap_or(5.0);
                made("sklearn.Pipeline", vec![first], Size::of(times))
            }
            "train_test_split" => {
                let mut parts = Vec::new();
                for value in &given.all {
                    let size = self.size(value).unwrap_or_else(Size::one);
                    self.charge(Kind::Compute, &size.scaled(30.0 * NS), None);
                    parts.push(self.with_size(value, &size.scaled(0.75)));
                    parts.push(self.with_size(value, &size.scaled(0.25)));
                }
                Value::Tuple(parts.into())
            }
            "KFold"
            | "StratifiedKFold"
            | "TimeSeriesSplit"
            | "ShuffleSplit"
            | "GroupKFold"
            | "StratifiedShuffleSplit" => {
                let folds = given.number(0, "n_splits").unwrap_or(5.0);
                made("sklearn.KFold", Vec::new(), Size::of(folds))
            }
            "cross_val_score" | "cross_validate" | "cross_val_predict" => {
                let Value::Object(model) = &first else {
                    return self.stop_at_call(name);
                };
                let folds = given.number(9, "cv").unwrap_or(5.0);
                let data = Given {
                    all: given.all.iter().skip(1).cloned().collect(),
                    ..Given::default()
                };
                let start = self.charges.len();
                self.call_on_object(model, "fit", &data)?;
                self.call_on_object(model, "predict", &data)?;
                for charge in &mut self.charges[start..] {
                    charge.size = charge.size.scaled(folds);
                }
                match name {
                    "cross_val_predict" => {
                        let rows = self.rows_in(&data);
                        array(vec![rows])
                    }
                    _ => array(vec![Size::of(folds)]),
                }
            }
            "silhouette_score" | "silhouette_samples" => {
                let shape = self.shape_of(&first).unwrap_or_default();
                self.compare_all(&shape, &shape, 2.0);
                match name {
                    "silhouette_score" => Value::VALUE,
                    _ => array(shape.first().cloned().into_iter().collect()),
                }
            }
            "scale" | "minmax_scale" | "normalize" | "resample" | "shuffle" | "robust_scale" => {
                self.through(given, 15.0, Kind::Compute);
                first
            }
            "clone" => first,
            "set_config" | "config_context" | "make_scorer" => Value::VALUE,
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
                let other = given
                    .all
                    .get(1)
                    .cloned()
                    .filter(|other| other.literal().is_none());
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
            _ => return self.call_model_nobody_knows(path, name, given),
        })
    }

    fn call_model_nobody_knows(&mut self, path: &str, name: &str, given: &Given) -> Res<Value> {
        // Making one takes no time. What it does with the data later is the question.
        match name.starts_with(char::is_uppercase) {
            true => Ok(Value::object(path)),
            false => self.call_unknown(&Value::known(path), path, given),
        }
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
        let data = given.all.first().or_else(|| given.every().next());
        let data = data.cloned().unwrap_or(Value::None);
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
                let few = given.number(9, "n_components");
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
                let rows = self.rows_in(given);
                let part = |share: f64| array(vec![rows.scaled(share)]);
                let folds = of.times.number().unwrap_or(5.0).max(2.0);
                let pair = [part(1.0 - 1.0 / folds), part(1.0 / folds)];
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
                "get_params" | "set_params" | "get_feature_names_out" | "set_output" => {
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
        if let Some(name) = path.strip_prefix("linalg.") {
            return self.call_numpy(&format!("linalg.{name}"), given);
        }
        if path.starts_with("fft") {
            return self.call_numpy(&format!("fft.{name}"), given);
        }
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
            "spatial.distance.squareform" => return self.stop_at_call(name),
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
            "stats.gaussian_kde" => return self.stop_at_call(name),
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
                let mut own = vec![start];
                own.extend((0..12).map(|_| Value::VALUE));
                let own = Given {
                    all: own,
                    ..Given::default()
                };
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
                    Some(("signal" | "ndimage" | "special", _)) | Some(("stats", "zscore")) => {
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
        if !has(SEABORN, name) {
            return self.stop_at_call(name);
        }
        let mut most = Size::one();
        for value in given.every().cloned().collect::<Vec<_>>() {
            let all = self.volume(&value);
            most = self.larger(&all, &most);
        }
        self.draw(&most, 2_000.0);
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
        let mut all = Size::default();
        for value in given.every().cloned().collect::<Vec<_>>() {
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
