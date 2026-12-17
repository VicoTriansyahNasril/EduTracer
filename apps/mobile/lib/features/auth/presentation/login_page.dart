import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../system/presentation/health_cubit.dart';
import '../data/auth_models.dart';
import 'auth_cubit.dart';

String failureMessage(AuthFailure failure) => switch (failure) {
  AuthFailure.invalidCredentials => 'Email atau kata sandi salah',
  AuthFailure.accountDisabled => 'Akun Anda dinonaktifkan',
  AuthFailure.noActiveMembership =>
    'Anda belum terdaftar aktif di sekolah mana pun',
  AuthFailure.tooManyAttempts => 'Terlalu banyak percobaan, coba lagi nanti',
  AuthFailure.sessionInvalid => 'Sesi Anda berakhir, silakan masuk lagi',
  AuthFailure.network => 'Tidak dapat terhubung ke server',
  AuthFailure.unknown => 'Terjadi kesalahan, coba lagi',
};

class LoginPage extends StatefulWidget {
  const LoginPage({super.key});

  @override
  State<LoginPage> createState() => _LoginPageState();
}

class _LoginPageState extends State<LoginPage> {
  final _form = GlobalKey<FormState>();
  final _email = TextEditingController();
  final _password = TextEditingController();
  bool _obscure = true;

  @override
  void dispose() {
    _email.dispose();
    _password.dispose();
    super.dispose();
  }

  void _submit() {
    if (!_form.currentState!.validate()) return;
    context.read<AuthCubit>().login(_email.text, _password.text);
  }

  static String? _required(String? v) =>
      (v == null || v.trim().isEmpty) ? 'Wajib diisi' : null;

  @override
  Widget build(BuildContext context) {
    final state = context.watch<AuthCubit>().state;
    final (submitting, notice) = switch (state) {
      Unauthenticated(:final submitting, :final failure?) => (
        submitting,
        failureMessage(failure),
      ),
      Unauthenticated(:final submitting, sessionExpired: true) => (
        submitting,
        'Sesi Anda berakhir, silakan masuk lagi',
      ),
      Unauthenticated(:final submitting) => (submitting, null),
      _ => (false, null),
    };
    final theme = Theme.of(context);

    return Scaffold(
      body: SafeArea(
        child: Center(
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(24),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 420),
              child: Form(
                key: _form,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Text(
                      'EduTracer',
                      style: theme.textTheme.headlineMedium,
                      textAlign: TextAlign.center,
                    ),
                    const SizedBox(height: 32),
                    if (notice != null) ...[
                      Text(
                        notice,
                        style: TextStyle(color: theme.colorScheme.error),
                        textAlign: TextAlign.center,
                      ),
                      const SizedBox(height: 16),
                    ],
                    TextFormField(
                      controller: _email,
                      decoration: const InputDecoration(labelText: 'Email'),
                      keyboardType: TextInputType.emailAddress,
                      autofillHints: const [AutofillHints.email],
                      textInputAction: TextInputAction.next,
                      validator: _required,
                    ),
                    const SizedBox(height: 12),
                    TextFormField(
                      controller: _password,
                      decoration: InputDecoration(
                        labelText: 'Kata sandi',
                        suffixIcon: IconButton(
                          tooltip: _obscure
                              ? 'Tampilkan kata sandi'
                              : 'Sembunyikan kata sandi',
                          icon: Icon(
                            _obscure ? Icons.visibility : Icons.visibility_off,
                          ),
                          onPressed: () => setState(() => _obscure = !_obscure),
                        ),
                      ),
                      obscureText: _obscure,
                      autofillHints: const [AutofillHints.password],
                      onFieldSubmitted: (_) => submitting ? null : _submit(),
                      validator: _required,
                    ),
                    const SizedBox(height: 24),
                    FilledButton(
                      onPressed: submitting ? null : _submit,
                      child: submitting
                          ? const SizedBox.square(
                              dimension: 20,
                              child: CircularProgressIndicator(strokeWidth: 2),
                            )
                          : const Text('Masuk'),
                    ),
                    const SizedBox(height: 32),
                    const _ServerStatus(),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _ServerStatus extends StatelessWidget {
  const _ServerStatus();

  @override
  Widget build(BuildContext context) {
    final style = Theme.of(context).textTheme.bodySmall;
    return BlocBuilder<HealthCubit, HealthState>(
      builder: (context, state) => switch (state) {
        HealthChecking() => Text(
          'Memeriksa server…',
          style: style,
          textAlign: TextAlign.center,
        ),
        HealthOnline(:final version) => Text(
          'Server terhubung (v$version)',
          style: style,
          textAlign: TextAlign.center,
        ),
        // Wraps onto two lines on narrow screens and large text.
        HealthOffline() => Wrap(
          alignment: WrapAlignment.center,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            Text(
              'Server tidak dapat dihubungi',
              style: style,
              textAlign: TextAlign.center,
            ),
            TextButton(
              onPressed: () => context.read<HealthCubit>().check(),
              child: const Text('Coba lagi'),
            ),
          ],
        ),
      },
    );
  }
}
