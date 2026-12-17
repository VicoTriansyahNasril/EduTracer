import 'package:edutracer/app/router.dart';
import 'package:edutracer/features/guardians/data/guardian_models.dart';
import 'package:edutracer/features/guardians/data/guardians_api.dart';
import 'package:edutracer/features/guardians/presentation/link_child_page.dart';
import 'package:edutracer/features/guardians/presentation/parent_home.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:mocktail/mocktail.dart';

class _MockApi extends Mock implements GuardiansApi {}

const sari = Child(
  id: 'c1',
  name: 'Sari',
  relationship: Relationship.mother,
  className: 'X-1',
);
const budi = Child(id: 'c2', name: 'Budi', relationship: Relationship.mother);

void main() {
  late _MockApi api;

  setUp(() => api = _MockApi());

  Widget app(GoRouter router) => RepositoryProvider<GuardiansApi>.value(
    value: api,
    child: MaterialApp.router(routerConfig: router),
  );

  GoRouter router() => GoRouter(
    routes: [
      GoRoute(
        path: '/',
        builder: (_, _) =>
            Scaffold(body: ListView(children: const [ParentHome()])),
      ),
      GoRoute(path: Routes.linkChild, builder: (_, _) => const LinkChildPage()),
      GoRoute(
        path: '/:a/:b',
        builder: (_, state) => Text('opened ${state.uri}'),
      ),
      GoRoute(path: '/:a', builder: (_, state) => Text('opened ${state.uri}')),
    ],
  );

  testWidgets('shortcuts open student pages for the selected child', (
    tester,
  ) async {
    when(() => api.children()).thenAnswer((_) async => [budi, sari]);
    await tester.pumpWidget(app(router()));
    await tester.pumpAndSettle();
    expect(find.text('Ibu dari Budi'), findsOneWidget);

    await tester.tap(find.text('Sari'));
    await tester.pump();
    expect(find.text('Ibu dari Sari · Kelas X-1'), findsOneWidget);

    await tester.tap(find.text('Nilai'));
    await tester.pumpAndSettle();
    expect(find.text('opened /nilai/saya?anak=c1'), findsOneWidget);
  });

  testWidgets('linking a child selects it', (tester) async {
    var linked = false;
    when(() => api.children())
        .thenAnswer((_) async => linked ? [budi, sari] : <Child>[]);
    when(() => api.link('abcd-2345')).thenAnswer((_) async {
      linked = true;
      return sari;
    });
    await tester.pumpWidget(app(router()));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Tautkan anak'));
    await tester.pumpAndSettle();

    final button = find.byKey(const Key('link-child'));
    await tester.enterText(find.byKey(const Key('invite-code')), 'abcd');
    await tester.pump();
    expect(tester.widget<FilledButton>(button).onPressed, isNull);
    await tester.enterText(find.byKey(const Key('invite-code')), 'abcd-2345');
    await tester.pump();
    await tester.tap(button);
    await tester.pumpAndSettle();

    expect(find.text('Ibu dari Sari · Kelas X-1'), findsOneWidget);
  });

  testWidgets('a wrong code shows the reason and stays', (tester) async {
    when(() => api.children()).thenAnswer((_) async => <Child>[]);
    when(() => api.link(any()))
        .thenThrow(const GuardianException(GuardianFailure.invalidCode));
    await tester.pumpWidget(
      RepositoryProvider<GuardiansApi>.value(
        value: api,
        child: const MaterialApp(home: LinkChildPage()),
      ),
    );
    await tester.enterText(find.byKey(const Key('invite-code')), 'ZZZZ9999');
    await tester.pump();
    await tester.tap(find.byKey(const Key('link-child')));
    await tester.pumpAndSettle();
    expect(find.textContaining('Kode undangan salah'), findsOneWidget);
  });
}
